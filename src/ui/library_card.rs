use super::skills::{lock, Hub};
use super::*;
use crate::agents::settings::{self as cs, LEVELS};
use crate::agents::skills as sk;
use crate::artifacts::Card;
use crate::ui::artifacts;

pub(super) const LIBRARY: usize = 0;
const FIRST: usize = 6;
const SORTS: [&[&[&str]]; 4] = [
    &[&["Newest", "Name", "Type"]],
    &[&["Source", "Name", "Edited"], &["Popular", "Name"]],
    &[&["Added", "Name", "On first"], &["Added", "Name", "Most plugins"], &["Added", "Event"]],
    &[&["Listed", "Name", "On first", "Status"], &["Suggested", "Name"]],
];
pub(super) const SEARCHED: usize = SORTS.len();
pub(super) const OFF: u64 = 4;

#[derive(Default)]
pub(super) struct Traits {
    pub name: String,
    pub on: Option<bool>,
    pub kind: String,
    pub n: u64,
}

pub(super) fn sorted(by: &str, items: &[Traits]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_cached_key(|&i| {
        let t = &items[i];
        let name = t.name.to_lowercase();
        match by {
            "Name" | "Event" => (0, String::new(), name),
            "On first" => (t.on.map_or(2, |on| !on as u64), String::new(), name),
            "Newest" | "Edited" | "Most plugins" => (u64::MAX - t.n, String::new(), name),
            "Status" => (t.n, String::new(), name),
            "Type" => (0, t.kind.clone(), name),
            _ => (0, String::new(), String::new()),
        }
    });
    order
}

pub(super) fn standing(state: &str) -> u64 {
    match state {
        "off" => OFF,
        "connected" => 3,
        s if s.starts_with("waiting") => 2,
        "needs sign-in" => 1,
        _ => 0,
    }
}

#[derive(Default)]
pub(super) struct Library {
    pub input: usize,
    pub here: bool,
    pub typing: bool,
    pub jump: Option<Jump>,
    glide: Rubber,
    row: Option<usize>,
    scroll: Scroll,
    seen: (String, bool, usize),
    at: Option<f32>,
    asked: bool,
    skills: Option<(Vec<PathBuf>, Vec<sk::Skill>)>,
    disk: Option<(f32, usize, Option<PathBuf>)>,
    have: Vec<String>,
    files: Vec<Value>,
    hits: [Vec<Hit>; 4],
    sort: [[usize; 3]; 4],
    held: HashMap<String, u64>,
}

impl Library {
    pub fn new(input: usize) -> Library {
        Library { input, ..Library::default() }
    }

    pub fn by(&self, tab: usize, page: usize) -> &'static str {
        SORTS[tab][page][self.sort[tab][page]]
    }

    pub fn hold(&mut self, key: String, now: u64, hold: bool) -> u64 {
        if hold {
            return *self.held.entry(key).or_insert(now);
        }
        self.held.insert(key, now);
        now
    }
}

#[derive(Default)]
pub(super) struct Jump {
    section: usize,
    level: usize,
    open: Option<String>,
    search: Option<String>,
}

#[derive(Clone)]
struct Hit {
    name: String,
    about: String,
    act: Act,
}

#[derive(Clone)]
enum Act {
    Page(String, Card),
    Skill(PathBuf, u64),
    Bundled(String, u64),
    Plugin(Option<bool>),
    Market,
    Get(String),
    Hook(usize),
    Server(String),
    Known(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Head(usize),
    Hit(usize, usize),
    Note(usize),
    More(usize),
    Empty,
    Online(usize),
}

fn found(hits: impl Iterator<Item = Hit>, q: &str, by: &str, mut hold: impl FnMut(&str, u64) -> u64) -> Vec<Hit> {
    let has = |s: &str| s.to_lowercase().contains(q);
    let about = |h: &Hit| match &h.act {
        Act::Server(state) if state != "off" => has(&h.about[state.len()..]),
        _ => has(&h.about),
    };
    let hits: Vec<Hit> = hits.filter(|h| has(&h.name) || about(h)).collect();
    let traits: Vec<Traits> = hits
        .iter()
        .map(|h| {
            let (on, kind, n) = match &h.act {
                Act::Page(_, c) => (None, c.kind.to_string(), c.at),
                Act::Skill(_, at) | Act::Bundled(_, at) => (None, String::new(), *at),
                Act::Plugin(on) => (Some(hold(&h.name, (*on == Some(true)) as u64) == 1), String::new(), 0),
                Act::Server(state) => {
                    let n = hold(&h.name, standing(state));
                    (Some(n != OFF), String::new(), n)
                }
                _ => (None, String::new(), OFF + 1),
            };
            Traits { name: h.name.clone(), on, kind, n }
        })
        .collect();
    let mut hits: Vec<Hit> = sorted(by, &traits).into_iter().map(|i| hits[i].clone()).collect();
    hits.sort_by_key(|h| !has(&h.name));
    hits
}

impl Shell {
    pub(super) fn library_query(&self, ui: &Ui) -> String {
        ui.inputs[self.library.input].text().trim().to_lowercase()
    }

    pub(super) fn library_bar(&mut self, ui: &mut Ui, p: &mut Panel, at: usize, area: Rect, focused: bool) -> (Rect, Rect) {
        let name = GROUPS[LIBRARY].tabs[at].2;
        let names = ["All", name];
        let own = at < SEARCHED;
        let wide = names.iter().map(|n| ui.measure(n, ui.px(13.0), Font::Text) + ui.px(S24)).sum::<f32>() + ui.px(2.0);
        let small = ui.px(12.0);
        let label_w = SORTS.get(at).into_iter().copied().flatten().copied().flatten().map(|s| ui.measure(s, small, Font::Text)).fold(0.0, f32::max);
        let chip_w = (label_w + ui.px(S16)).ceil();
        let field = Rect { w: if own { (area.w - wide - chip_w - ui.px(S12) * 2.0).max(0.0) } else { area.w }, h: ui.px(ROW), ..area };
        let free = p.adding.is_none() && p.menu.is_none() && p.file.as_ref().is_none_or(|f| !f.focus);
        if ui.input.pressed {
            self.library.typing = ui.hovered(field);
        }
        if focused && free && shortcut(ui, "Ctrl+F") {
            self.library.here ^= self.library.typing;
            self.library.typing = true;
        }
        let empty = self.library_query(ui).is_empty();
        let steps = ui.input.keys.iter().any(|k| matches!(k, Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp)));
        self.library.typing &= free && !(empty && steps);
        if focused && free && !empty && ui.key(NamedKey::Escape) {
            ui.set_input(self.library.input, "");
        }
        let top = field.h + ui.px(S12);
        let rest = Rect { y: area.y + top, h: (area.h - top).max(0.0), ..area };
        if !own {
            self.library.here = false;
            return (field, rest);
        }
        let here = self.library.here as usize;
        let pos = self.library.glide.toward(here as f32, ui.motion_dt());
        let tips = ["Search Artifacts, Skills, Plugins and Connectors at once".to_string(), format!("Search only {name}. Ctrl+F in the box switches too")];
        let scope = Rect { x: area.x + area.w - wide - chip_w - ui.px(S12), y: area.y + ((field.h - ui.px(ROW_LIST)) * 0.5).round(), w: wide, h: ui.px(ROW_LIST) };
        if let Some(i) = pills(ui, &names, here, pos, scope, "library-scope", &tips) {
            (self.library.here, self.library.typing) = (i == 1, true);
        }
        let page = if empty { p.section.min(SORTS[at].len() - 1) } else { 0 };
        let chip = Rect { x: area.x + area.w - chip_w, w: chip_w, ..scope };
        ui.fill(chip, ui.px(ROUND), super::super::KEY);
        ui.button(chip);
        if ui.clicked(chip) {
            let sort = &mut self.library.sort[at][page];
            *sort = (*sort + 1) % SORTS[at][page].len();
            (self.library.row, p.row, self.library.scroll.target, p.scroll.target) = (None, None, 0.0, 0.0);
            self.library.held.clear();
        }
        let by = self.library.by(at, page);
        let w = ui.measure(by, small, Font::Text);
        ui.text_in(by, Rect { x: chip.x + ((chip.w - w) * 0.5).round(), ..chip }, small, TEXT, Font::Text, Some(chip));
        ui.hint(chip, &format!("The order of {name}. Click to change it"));
        ui.describe("library-sort", Role::Button, format!("{name} sorted by {by}"), chip);
        (field, rest)
    }

    fn library_folder(&self, v: &View, p: &Panel, skills: bool) -> Option<PathBuf> {
        let own = p.all().find(|q| if skills { q.skills || q.plugins } else { q.connectors });
        let chat = p.from.as_deref().and_then(|id| v.store.get(id)).filter(|a| a.parent.is_none() && (v.live)(&a.id));
        let folder = own.map_or_else(|| chat.map(|a| a.folder.clone()).or(self.config.folder.clone()), |q| q.folder.clone());
        if skills && own.is_none() { self.skills_folder(folder) } else { folder }
    }

    fn library_load(&mut self, ui: &mut Ui, v: &View, p: &Panel, q: &str, hold: bool) {
        let by = [0, 1, 2, 3].map(|tab| self.library.by(tab, 0));
        let by = |tab: usize| if self.library.sort[tab][0] == 0 { "" } else { by[tab] };
        let by = [0, 1, 2, 3].map(by);
        let (folder, shelf) = (self.library_folder(v, p, false), self.library_folder(v, p, true));
        if !std::mem::replace(&mut self.library.asked, true) {
            if !p.all().any(|q| q.skills || q.plugins) && lock(&self.skills).markets.is_none() {
                self.plugin_job(shelf.clone(), None, |_, _| Ok(String::new()));
            }
            if !p.all().any(|q| q.connectors) {
                self.load_connectors(folder);
            }
        }
        let user = self.skills_root();
        let dirs: Vec<PathBuf> = (0..2).map_while(|s| sk::dir(s, shelf.as_deref(), user.as_deref())).collect();
        if self.library.at.is_none_or(|t| ui.time - t > 2.0) {
            self.library.at = Some(ui.time);
            self.scan_skills(&dirs, &user);
        }
        if let Some((dirs, skills, _)) = lock(&self.skills).scan.take_if(|s| s.0 == dirs) {
            self.library.skills = Some((dirs, skills));
        }
        self.read_made(ui, v.store);
        let pages = self.made.1.iter().flat_map(|m| m.cards.iter().map(|c| Hit { name: c.name.clone(), about: format!("{} · {}", artifacts::about(c).0, crate::privacy::chat(&m.id, &m.title)), act: Act::Page(m.id.clone(), c.clone()) }));
        let pages = found(pages, q, by[0], |_, n| n);
        let skills = self.library.skills.iter().flat_map(|s| &s.1).map(|s| {
            let act = s.scope.split_once('@').map_or_else(|| Act::Skill(s.dir.clone(), s.edited), |(plugin, _)| Act::Bundled(plugin.into(), s.edited));
            Hit { name: s.name.clone(), about: s.error.clone().unwrap_or(s.description.clone()), act }
        });
        let skills = found(skills, q, by[1], |_, n| n);
        let (busy, markets) = {
            let h = lock(&self.skills);
            (h.busy.len(), h.markets.clone())
        };
        if self.library.disk.as_ref().is_none_or(|d| ui.time - d.0 > 2.0 || (d.1, &d.2) != (busy, &shelf)) {
            self.library.have = cs::plugins(user.as_deref());
            self.library.files = (0..LEVELS.len()).map_while(|l| cs::path(l, shelf.as_deref(), user.as_deref())).map(|f| cs::load(&f).unwrap_or_default()).collect();
            self.library.disk = Some((ui.time, busy, shelf));
        }
        let (have, files) = (&self.library.have, &self.library.files);
        let markets: Vec<sk::Market> = markets.and_then(Result::ok).unwrap_or_default();
        let about = |id: &str| markets.iter().find_map(|m| m.plugins.iter().find(|(name, _)| id.strip_prefix(name.as_str()).and_then(|r| r.strip_prefix('@')) == Some(m.name.as_str()))).map_or(String::new(), |x| x.1.clone());
        let on = |id: &str| files.first().and_then(|v| v["enabledPlugins"][id].as_bool());
        let mut plugins: Vec<Hit> = have.iter().map(|id| Hit { name: id.clone(), about: about(id), act: Act::Plugin(on(id)) }).collect();
        plugins.extend(markets.iter().map(|m| Hit { name: m.name.clone(), about: format!("Marketplace · {} · {}", m.source, inspect::plural(m.plugins.len(), "plugin")), act: Act::Market }));
        plugins.extend(markets.iter().flat_map(|m| m.plugins.iter().map(move |(name, about)| (format!("{name}@{}", m.name), name, about))).filter(|x| !have.contains(&x.0)).map(|(id, name, about)| Hit { name: name.clone(), about: about.clone(), act: Act::Get(id) }));
        plugins.extend(files.iter().enumerate().flat_map(|(l, v)| cs::entries(v, 4).into_iter().map(move |h| Hit { name: h, about: format!("Hook · {} settings", LEVELS[l]), act: Act::Hook(l) })));
        let plugins = found(plugins.into_iter(), q, by[2], |id, n| self.library.hold(format!("plugin:0:{id}"), n, hold));
        let servers = self.connectors.lock().unwrap_or_else(|e| e.into_inner()).servers.clone().and_then(Result::ok).unwrap_or_default();
        let known = (0..KNOWN.len()).filter(|&k| !has_known(&servers, k)).map(|k| Hit { name: KNOWN[k].0.into(), about: KNOWN[k].1.into(), act: Act::Known(k) });
        let mine = servers.iter().map(|s| Hit { name: s.name.clone(), about: if s.state == "off" { s.target.clone() } else { format!("{} · {}", s.state, s.target) }, act: Act::Server(s.state.clone()) });
        let connectors = found(mine.chain(known), q, by[3], |name, n| self.library.hold(format!("mcp:{name}"), n, hold));
        self.library.hits = [pages, skills, plugins, connectors];
    }

    fn library_note(&self, s: usize) -> Option<(String, [u8; 4], bool)> {
        let list = |state: Option<Option<String>>, what: &str| match state {
            None => Some((format!("Loading the {what}…"), DIM, true)),
            Some(Some(e)) => Some((format!("Could not list the {what}: {e}"), RED, false)),
            Some(None) => None,
        };
        match s {
            1 if self.library.skills.is_none() => Some(("Reading your skills…".into(), DIM, true)),
            2 => list(lock(&self.skills).markets.as_ref().map(|m| m.as_ref().err().cloned()), "marketplaces"),
            3 => list(self.connectors.lock().unwrap_or_else(|e| e.into_inner()).servers.as_ref().map(|m| m.as_ref().err().cloned()), "servers"),
            _ => None,
        }
    }

    pub(super) fn library_land(&mut self, ui: &mut Ui, p: &mut Panel, to: Jump) {
        self.show_skill_file(ui, p, None);
        (p.section, p.tab, p.sub) = (to.section, to.level, to.open.clone().filter(|_| !p.connectors));
        (p.row, p.adding, p.doc, p.extras, p.menu, p.scroll) = (None, None, None, None, None, Scroll::default());
        p.reveal = to.open.is_some() || (p.connectors && to.search.is_some());
        if p.connectors {
            self.mcp_open(to.open, p.folder.clone());
        }
        if let Some(q) = to.search {
            if p.connectors {
                self.registry_search(&q);
            }
            p.search = q;
        }
    }

    pub(super) fn library_ask(&mut self, ui: &mut Ui, old: &str) {
        (self.library.here, self.library.typing) = (true, true);
        ui.set_input(self.library.input, old);
    }

    fn library_go(&mut self, ui: &mut Ui, p: &mut Panel, tab: usize, to: Jump) {
        ui.set_input(self.library.input, "");
        self.library.typing = false;
        let id = GROUPS[LIBRARY].tabs[tab].0;
        if p.kind() == id {
            self.library_land(ui, p, to);
        } else {
            (self.turn_to, self.library.jump) = (Some(id), Some(to));
        }
    }

    fn switch_plugin(&mut self, id: &str) {
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        let Some(path) = cs::path(0, None, self.skills_root().as_deref()) else { return };
        match cs::load(&path) {
            Ok(before) => {
                let mut v = before.clone();
                let on = v["enabledPlugins"][id].as_bool() == Some(true);
                cs::set(&mut v, &["enabledPlugins", id], Some(Value::Bool(!on)));
                self.keep_settings(&path, Some(before), &v);
                self.library.disk = None;
            }
            Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
        }
    }

    pub(super) fn library_results(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, at: usize, area: Rect, focused: bool) {
        let (size, small, row, inset) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
        let (q, here) = (self.library_query(ui), self.library.here);
        let view = ui.bleed(area);
        let seen = (q.clone(), here, at);
        if self.library.seen != seen {
            (self.library.seen, self.library.row, self.library.scroll) = (seen, None, Scroll::default());
        }
        let hold = ui.hovered(view) || self.library.row.is_some();
        self.library_load(ui, v, p, &q, hold);
        let tabs = &GROUPS[LIBRARY].tabs[..SEARCHED];
        let (hits, notes) = (self.library.hits.clone(), [0, 1, 2, 3].map(|s| self.library_note(s)));
        let mut lines = Vec::new();
        for s in (0..tabs.len()).filter(|&s| !here || s == at) {
            let (n, note) = (hits[s].len(), notes[s].is_some());
            if n == 0 && !note {
                continue;
            }
            lines.push(Line::Head(s));
            let shown = if here || n <= FIRST + 1 { n } else { FIRST };
            lines.extend((0..shown).map(|k| Line::Hit(s, k)));
            if shown < n {
                lines.push(Line::More(s));
            }
            if note {
                lines.push(Line::Note(s));
            }
        }
        if lines.is_empty() {
            lines.push(Line::Empty);
        }
        lines.extend([1, 3].into_iter().filter(|&s| !here || s == at).map(Line::Online));
        let usable = |l: &Line| match l {
            Line::Hit(s, k) => match &hits[*s][*k].act {
                Act::Page(_, c) => artifacts::press(c).is_some(),
                Act::Bundled(..) => false,
                _ => true,
            },
            Line::More(_) | Line::Online(_) => true,
            _ => false,
        };
        let step = if focused { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let mut i = self.library.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
            while (0..lines.len() as i32).contains(&(i + step)) {
                i += step;
                if usable(&lines[i as usize]) {
                    self.library.row = Some(i as usize);
                    let (top, s) = (i as f32 * row, &mut self.library.scroll);
                    s.target = s.target.clamp((top + row - view.h).min(top), top);
                    break;
                }
            }
        }
        let activate = focused && ui.key(NamedKey::Enter);
        let (plug_busy, plug_failed) = {
            let h: std::sync::MutexGuard<Hub> = lock(&self.skills);
            (h.busy.clone(), h.failed.clone())
        };
        let (mcp_busy, mcp_failed) = {
            let c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            (c.busy.clone(), c.failed.clone())
        };
        let y0 = ui.scroll_top(&mut self.library.scroll, view, lines.len() as f32 * row + inset);
        let mut turn = None;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + i as f32 * row, view.w, row);
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let chosen = focused && self.library.row == Some(i);
            let link = matches!(line, Line::Head(_)) && !here;
            if (usable(&line) || link) && (ui.hovered(shown) || chosen) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let picked = (usable(&line) || link) && (ui.clicked(shown) || (activate && chosen));
            match line {
                Line::Head(s) => {
                    let (name, n) = (tabs[s].2, ui.count_n(&format!("library:{}", tabs[s].0), hits[s].len()).to_string());
                    let w = ui.text_in(name, label, small, TEXT, Font::Strong, Some(view));
                    ui.text_in(&n, Rect { x: label.x + w + ui.px(S8), ..label }, small, DIM, Font::Text, Some(view));
                    if link {
                        let w = ui.measure(CHEVRON_RIGHT, ui.px(10.0), Font::Icon);
                        ui.text_in(CHEVRON_RIGHT, Rect { x: label.x + label.w - w, ..label }, ui.px(10.0), DIM, Font::Icon, Some(view));
                        ui.hint(shown, &format!("Show these results in {name}"));
                    }
                    ui.describe(format!("library-head:{}", tabs[s].0), if link { Role::Button } else { Role::Heading }, format!("{name}, {}", inspect::plural(hits[s].len(), "result")), shown);
                    turn = turn.or(picked.then_some(s));
                }
                Line::More(s) => {
                    let said = ui.counted(&format!("library-more:{}", tabs[s].0), [hits[s].len() as f64], |[n]| format!("Show all {n} in {}", tabs[s].2));
                    ui.text_in(&said, label, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("library-more:{}", tabs[s].0), Role::Button, said, shown);
                    turn = turn.or(picked.then_some(s));
                }
                Line::Note(s) => {
                    let (said, tone, busy) = notes[s].clone().unwrap_or((String::new(), DIM, false));
                    if busy {
                        ui.loading(&said, label, small, tone, Some(view));
                    } else {
                        let fitted = ui.fit(&said, small, Font::Text, label.w);
                        ui.text_in(&fitted, label, small, tone, Font::Text, Some(view));
                        ui.hint(shown, &said);
                    }
                    ui.describe(format!("library-note:{}", tabs[s].0), if tone == RED { Role::Alert } else { Role::Label }, said, shown);
                }
                Line::Empty => {
                    let said = format!("Nothing in {} matches “{q}”", if here { tabs[at].2 } else { "your library" });
                    let fitted = ui.fit(&said, size, Font::Text, label.w);
                    ui.text_in(&fitted, label, size, DIM, Font::Text, Some(view));
                    ui.describe("library-none", Role::Label, said, shown);
                }
                Line::Online(s) => {
                    let (place, tip) = if s == 1 {
                        ("skills.sh", "Searches the public skills.sh directory. The words you type are sent to skills.sh")
                    } else {
                        ("the MCP registry", "Searches the public MCP registry for a server to add. The words you type are sent to registry.modelcontextprotocol.io")
                    };
                    let said = format!("Search {place} for “{q}”");
                    ui.text_in(FIND, label, small, DIM, Font::Icon, Some(view));
                    let text = Rect { x: label.x + ui.px(S24), w: label.w - ui.px(S24), ..label };
                    let fitted = ui.fit(&said, size, Font::Text, text.w);
                    ui.text_in(&fitted, text, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, tip);
                    ui.describe(format!("library-online:{}", tabs[s].0), Role::Button, said, shown);
                    if picked {
                        self.library_go(ui, p, s, Jump { section: 1, search: Some(q.clone()), ..Jump::default() });
                    }
                }
                Line::Hit(s, k) => {
                    let hit = &hits[s][k];
                    let id = match &hit.act {
                        Act::Get(id) => id.clone(),
                        Act::Known(k) => known_id(*k),
                        _ => hit.name.clone(),
                    };
                    let (busy, failed) = match s {
                        2 => (plug_busy.get(&id).cloned(), plug_failed.get(&id)),
                        3 => (mcp_busy.get(&id).map(|b| b.to_string()), mcp_failed.get(&id)),
                        _ => (None, None),
                    };
                    let mut right = label.x + label.w;
                    let word = match &hit.act {
                        Act::Get(..) => Some("Install"),
                        Act::Known(k) => Some(known_word(*k)),
                        _ => None,
                    };
                    let mut chip = None;
                    let mut track = None;
                    match (&busy, word, &hit.act) {
                        (Some(doing), ..) => right = ui.loading_before(doing, right, label, small, DIM, Some(view)),
                        (_, Some(word), _) => {
                            let c = word_chip(ui, word, right, r, view);
                            (chip, right) = (Some(c), c.x);
                        }
                        (_, _, Act::Server(_) | Act::Plugin(_)) if !matches!(&hit.act, Act::Server(state) if state.starts_with("waiting")) => {
                            let (key, on) = match &hit.act {
                                Act::Server(state) => ("library-mcp", state != "off"),
                                act => ("library-plugin", matches!(act, Act::Plugin(Some(true)))),
                            };
                            let t = switch_track(ui, right, r);
                            right = t.x;
                            if t.within(&view) {
                                ui.switch(&format!("switch:{key}:{}", hit.name), t, on, super::super::KEY);
                            }
                            track = Some(Rect::new(t.x - ui.px(4.0), r.y, t.w + ui.px(8.0), row).intersect(&view));
                        }
                        (_, _, Act::Page(..)) => {}
                        (_, _, act) => {
                            let (mark, font) = match act {
                                Act::Bundled(plugin, _) => (plugin.as_str(), Font::Text),
                                _ => (CHEVRON_RIGHT, Font::Icon),
                            };
                            let at = if font == Font::Icon { ui.px(10.0) } else { small };
                            let mark = ui.fit(mark, at, font, label.w * 0.3);
                            right -= ui.measure(&mark, at, font);
                            ui.text_in(&mark, Rect { x: right, ..label }, at, DIM, font, Some(view));
                        }
                    }
                    let text = Rect { w: (right - label.x - ui.px(S12)).max(0.0), ..label };
                    let (rest, tone) = failed.map_or((hit.about.as_str(), DIM), |e| (e.as_str(), RED));
                    let rest = rest.lines().next().unwrap_or_default();
                    let font = if matches!(hit.act, Act::Hook(_)) { Font::Mono } else { Font::Text };
                    let name = ui.fit(&hit.name, size, font, text.w * if rest.is_empty() { 1.0 } else { 0.55 });
                    let nw = ui.text_in(&name, text, size, TEXT, font, Some(view)) + ui.px(S12);
                    let fitted = ui.fit(rest, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&fitted, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, tone, Font::Text, Some(view));
                    let tip = match &hit.act {
                        Act::Page(_, c) => artifacts::press(c).map_or("Missing: the file is no longer there", |p| p.1).to_string(),
                        Act::Skill(..) => "Opens it in Skills with its files".into(),
                        Act::Bundled(plugin, _) => format!("Comes with the plugin {plugin}, so it is not edited here"),
                        Act::Plugin(None) => "Not set yet. Click to turn it on in your user settings".into(),
                        Act::Plugin(_) => "Click to turn it on or off in your user settings".into(),
                        Act::Market => "Opens it in Marketplaces with its plugins".into(),
                        Act::Get(id) => format!("{id}. Install adds it for you in every folder; new chats load it"),
                        Act::Hook(_) => "Opens it in Hooks".into(),
                        Act::Server(_) => "Opens it in Connectors with its tools and logs; the switch turns it on or off in this folder".into(),
                        Act::Known(k) => known_tip(*k),
                    };
                    ui.hint(shown, &[hit.name.as_str(), rest, tip.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"));
                    ui.describe(format!("library:{}:{id}", tabs[s].0), if usable(&line) { Role::Button } else { Role::Label }, format!("{}, {rest}. {tip}", hit.name), shown);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = match &hit.act {
                        Act::Plugin(on) => Some(if *on == Some(true) { "on" } else { "off" }.into()),
                        _ => None,
                    };
                    let flip = track.is_some_and(|t| ui.clicked(t));
                    if let (Some(t), Act::Server(state)) = (track, &hit.act) {
                        ui.describe(format!("library-switch:{id}"), Role::CheckBox, format!("{} on in this folder", hit.name), t);
                        let node = ui.access.len() - 1;
                        ui.access[node].value = Some(if state == "off" { "off" } else { "on" }.into());
                        if flip {
                            let folder = self.library_folder(v, p, false);
                            self.mcp_toggle(&hit.name, state == "off", folder);
                        }
                    }
                    if busy.is_some() || !picked || flip {
                    } else if let Act::Get(..) | Act::Known(_) = &hit.act {
                        if chip.is_some_and(|c| ui.clicked(c)) || (activate && chosen) {
                            match &hit.act {
                                Act::Known(k) => {
                                    let folder = self.library_folder(v, p, false);
                                    self.get_known(*k, folder);
                                }
                                _ => {
                                    let folder = self.library_folder(v, p, true);
                                    self.plugin_cli(&id, sk::plugin_args("install", &id, "user"), "Installing…", format!("Installed {id}: new chats load it"), folder);
                                }
                            }
                        }
                    } else {
                        let open = |section, open: String| Jump { section, open: Some(open), ..Jump::default() };
                        match &hit.act {
                            Act::Page(chat, c) => {
                                if let Some((what, _)) = artifacts::press(c) {
                                    artifacts::run(ui, c, what);
                                }
                                if let Some((path, _)) = ui.preview.take() {
                                    self.reveal = Some((chat.clone(), Some(path)));
                                }
                            }
                            Act::Skill(dir, _) => self.library_go(ui, p, 1, open(0, dir.to_string_lossy().into_owned())),
                            Act::Market => self.library_go(ui, p, 2, open(1, hit.name.clone())),
                            Act::Hook(level) => self.library_go(ui, p, 2, Jump { section: 2, level: *level, ..Jump::default() }),
                            Act::Server(_) => self.library_go(ui, p, 3, open(0, hit.name.clone())),
                            Act::Plugin(_) => self.switch_plugin(&hit.name),
                            _ => {}
                        }
                    }
                }
            }
            if chosen {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.scroll_cue(self.library.scroll.pos, self.library.scroll.content, view);
        if let Some(s) = turn {
            self.library.here = true;
            self.turn_to = (s != at).then_some(tabs[s].0).or(self.turn_to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connector_is_found_by_its_name_or_address_and_not_by_its_state() {
        let server = |name: &str, target: &str| Hit { name: name.into(), about: format!("connected · {target}"), act: Act::Server("connected".into()) };
        let names = |q: &str| found([server("docs", "npx docs-server"), server("context7", "npx c7")].into_iter(), q, "", |_, n| n).into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!((names("co"), names("server")), (vec!["context7".to_string()], vec!["docs".to_string()]));
    }

    #[test]
    fn a_library_list_sorts_by_name_state_age_or_type_and_else_keeps_its_order() {
        let row = |name: &str, on, kind: &str, n| Traits { name: name.into(), on, kind: kind.into(), n };
        let items = [row("Beta", Some(false), "pdf", 1), row("alpha", None, "xlsx", 3), row("gamma", Some(true), "docx", 2)];
        let got = ["Listed", "Name", "On first", "Newest", "Status", "Type"].map(|by| sorted(by, &items));
        assert_eq!(got, [vec![0, 1, 2], vec![1, 0, 2], vec![2, 0, 1], vec![1, 2, 0], vec![0, 2, 1], vec![2, 0, 1]]);
    }

    #[test]
    fn a_switched_row_stays_in_place_until_the_pointer_leaves_the_list() {
        let mut l = Library::default();
        assert_eq!([(1, false), (0, true), (0, false)].map(|(on, hold)| l.hold("plugin:0:a".into(), on, hold)), [1, 1, 0]);
    }
}
