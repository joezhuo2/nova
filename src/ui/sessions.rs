use super::icons::{CHEVRON_DOWN, CHEVRON_RIGHT, CHEVRON_UP, CLOUD, CROSS, DELETE, VIEW};
use crate::util::lock;
use super::bar::{Action, CARD_GLASS, CONFIRM_SECS, FRESH, edge_at, model_label, shortcut};
use super::inspect::{ago, duration, mark, plural, status_word};
use super::nest::{self, ACTIVE, ARCHIVED, Nest, TEMP, Tree};
const MADE_UP: [&str; 3] = [TEMP, ACTIVE, ARCHIVED];
use super::{DIM, Font, HOVER, KEY, LINE, Menu, RED, Rect, SELECTED, Scroll, TEXT, Ui, ROUND, ROUND_CARD, ROW, ROW_HEAD, ROW_LIST, S12, S16, S24, S32, S4, S8};
use crate::agents::import::{self, Old};
use crate::agents::search::{self, Found, Hit};
use crate::agents::{Agent, Source, Status, Store, relay};
use crate::privacy::{Kind, Name};
use crate::config::Config;
use accesskit::Role;
use glam::Vec2;
use super::{FastMap as HashMap, FastSet as HashSet};
use std::borrow::Borrow;
use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use winit::keyboard::NamedKey;

const SORTS: [&str; 4] = ["Recent", "Status", "Name", "Folder"];
pub const TOGGLE: &str = "\u{E90C}";
const SEARCH: &str = "\u{E721}";
const TOP: &str = "\u{E70E}";
const RENAME: &str = "\u{E70F}";
pub(super) const MESSAGE: &str = "\u{E724}";
const ARCHIVE: &str = "\u{E896}";
const UNARCHIVE: &str = "\u{E898}";
const FOLDER: &str = "\u{E8B7}";
const STAR: &str = "\u{2605}";
const UNSTAR: &str = "\u{2606}";
// past this many subagents under one session the older ones fold into a "+N more" row
const INTO: f32 = 0.25;
const SUBS: usize = 4;
const CHAT_SIZES: usize = 100;
const MADE: usize = 500;
const RESCAN: f32 = 60.0;
const LINGER: f32 = 4.0;

pub struct Sessions {
    pub open: bool,
    pub pinned: bool,
    pub rect: Option<Rect>,
    input: usize,
    pub searching: bool,
    sort: usize,
    sel: usize,
    scroll: Scroll,
    offset: Vec2,
    grab: Option<Vec2>,
    handle: Rect,
    size: Vec2,
    resize: Option<(Vec2, Vec2, Vec2, Vec2)>,
    folded: bool,
    pub pull: Vec2,
    name: usize,
    renaming: Option<String>,
    removing: Option<(String, f32, bool)>,
    pub did: Option<Did>,
    show_archived: bool,
    picked: Vec<String>,
    anchor: Option<String>,
    bulk: Option<(f32, bool)>,
    collapsed: Vec<PathBuf>,
    unfolded: Vec<String>,
    messaging: Option<String>,
    unsent: std::collections::HashMap<String, String>,
    held: Option<String>,
    pub relay: Option<(String, String)>,
    asked: String,
    kept: Vec<Hit>,
    found: Option<Arc<Mutex<Found>>>,
    pub find: Option<(String, String)>,
    cards: Value,
    pub dock: Option<Rect>,
    pub shown: f32,
    pub fresh: Option<PathBuf>,
    pub plus: Option<PathBuf>,
    press: Option<(String, Vec2)>,
    pub drag: Option<String>,
    pub dropped: Option<String>,
    group_press: Option<(PathBuf, Vec2)>,
    group_drag: Option<PathBuf>,
    group_menu: Option<(PathBuf, Rect, Menu)>,
    pub menu: Option<(String, Rect)>,
    olds: Arc<Vec<Old>>,
    nest: (u64, Arc<Nest>),
    births: Vec<(PathBuf, SystemTime, SystemTime, Receiver<Option<SystemTime>>)>,
    scan: Option<import::Growing>,
    scanned: Option<f32>,
    loaded: bool,
    pub import: Option<Old>,
    pub restage: bool,
    ran: HashMap<String, f32>,
    laid: Option<Arc<Laid>>,
    settled: (u64, f32),
}

enum Slot {
    Session(usize),
    Sub(usize),
    More(String, usize),
    Group(PathBuf, usize, bool),
    Folder(nest::Seat, usize, bool),
    Old(Old),
}

#[derive(Default)]
struct Laid {
    sign: u64,
    parts: u64,
    at: f32,
    slots: Vec<Slot>,
    folders: Vec<(PathBuf, String)>,
    busy: Vec<String>,
    seen: HashSet<String>,
    count: usize,
    none: bool,
    archived: usize,
}

const RELAY: f32 = 5.0;

impl Laid {
    fn rows<'a>(&'a self, store: &'a Store) -> Vec<Row<'a>> {
        let row = |s: &'a Slot| match s {
            Slot::Session(i) => Row::Session(&store.agents[*i]),
            Slot::Sub(i) => Row::Sub(&store.agents[*i]),
            Slot::More(k, n) => Row::More(k, *n),
            Slot::Group(f, n, shut) => Row::Group(f, *n, *shut),
            Slot::Folder(s, n, shut) => Row::Folder(s, *n, *shut),
            Slot::Old(o) => Row::Old(o),
        };
        self.slots.iter().map(row).collect()
    }
}

fn slots(store: &Store, rows: &[Row]) -> Vec<Slot> {
    let at = |a: &Agent| (a as *const Agent as usize - store.agents.as_ptr() as usize) / size_of::<Agent>();
    let slot = |r: &Row| {
        Some(match r {
            Row::Session(a) => Slot::Session(at(a)),
            Row::Sub(a) => Slot::Sub(at(a)),
            Row::More(k, n) => Slot::More(k.to_string(), *n),
            Row::Group(f, n, shut) => Slot::Group(f.to_path_buf(), *n, *shut),
            Row::Folder(s, n, shut) => Slot::Folder((*s).clone(), *n, *shut),
            Row::Old(o) => Slot::Old((*o).clone()),
            Row::Label(..) | Row::Found(_) => return None,
        })
    };
    rows.iter().filter_map(slot).collect()
}

fn glance(store: &Store, olds: &[Old], config: &Config) -> u64 {
    let mut h = super::hasher();
    let place = |s: &str| (s.as_ptr() as usize, s.len());
    (olds.as_ptr() as usize, olds.len(), &config.folder, &config.recent, &config.archived_folders, store.agents.len(), store.called.len()).hash(&mut h);
    config.projects.iter().for_each(|p| (&p.folder, &p.folders, &p.name).hash(&mut h));
    for a in &store.agents {
        let home = a.home.as_os_str().as_encoded_bytes();
        (place(&a.id), place(&a.title), (home.as_ptr() as usize, home.len()), a.parent.as_deref().map(place), a.made_by.as_deref().map(place)).hash(&mut h);
        (a.status as u8, a.source as u8, a.scripted, a.ended, a.started).hash(&mut h);
    }
    h.finish()
}

fn parts(folders: &[(PathBuf, String)], open: &[f32], collapsed: &[PathBuf], ran: &HashMap<String, f32>) -> u64 {
    let mut h = super::hasher();
    folders.iter().zip(open).for_each(|(f, t)| (*t <= 0.0 && nest::closed(collapsed, &f.0)).hash(&mut h));
    let ids = ran.keys().fold(0u64, |sum, id| {
        let mut h = super::hasher();
        id.hash(&mut h);
        sum.wrapping_add(h.finish())
    });
    (ids, ran.len()).hash(&mut h);
    h.finish()
}

pub const DOCK_ROWS: usize = 5;

#[derive(Debug, PartialEq)]
pub enum Did {
    Rename(String, String),
    Delete(Vec<String>),
    Hidden,
}

impl Did {
    pub fn action(self) -> Action {
        match self {
            Did::Rename(id, name) => Action::Rename(id, name),
            Did::Delete(ids) => Action::Delete(ids),
            Did::Hidden => Action::Hidden,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Row<'a> {
    Session(&'a Agent),
    Sub(&'a Agent),
    More(&'a str, usize),
    Label(&'a str, bool),
    Found(&'a Hit),
    Group(&'a Path, usize, bool),
    Folder(&'a nest::Seat, usize, bool),
    Old(&'a Old),
}

impl Row<'_> {
    fn key(&self) -> Option<String> {
        Some(match self {
            Row::Session(a) | Row::Sub(a) => format!("chat:{}", a.id),
            Row::More(p, _) => format!("more:{p}"),
            Row::Found(h) => format!("found:{}", h.id),
            Row::Group(f, ..) => format!("group:{}", f.display()),
            Row::Folder(s, ..) => format!("folder:{}", s.key),
            Row::Old(o) => format!("old:{}", o.id),
            Row::Label(..) => return None,
        })
    }
}

fn matches(a: &Agent, q: &str) -> bool {
    let cloud = if a.cloud.is_some() { "cloud" } else { "" };
    q.is_empty() || [a.title.clone(), crate::config::folder_name(&a.home).unwrap_or_default(), model_label(&a.model), a.kind.clone(), cloud.into()].iter().any(|s| s.to_lowercase().contains(q))
}

type Subs<'a> = HashMap<&'a str, Vec<&'a Agent>>;

fn subs(store: &Store) -> Subs<'_> {
    let mut out = Subs::default();
    for s in store.agents.iter().rev() {
        if let Some(p) = &s.parent {
            out.entry(p).or_default().push(s);
        }
    }
    out
}

pub fn rows<'a>(subs: &Subs<'a>, list: &[&'a Agent], query: &str, unfolded: &[String], fold: bool) -> Vec<Row<'a>> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for &a in list {
        out.push(Row::Session(a));
        let mut subs = subs.get(a.id.as_str()).cloned().unwrap_or_default();
        if !matches(a, &q) {
            subs.retain(|s| matches(s, &q));
        }
        subs.sort_by_key(|s| !s.busy());
        let cap = if unfolded.contains(&a.id) { subs.len() } else if fold && q.is_empty() { 0 } else if subs.len() > SUBS { SUBS - 1 } else { subs.len() };
        out.extend(subs[..cap].iter().map(|&s| Row::Sub(s)));
        if cap < subs.len() {
            out.push(Row::More(&a.id, subs.len() - cap));
        }
    }
    out
}

pub fn shelved<'a>(mut list: Vec<&'a Agent>, starred: &[String], hidden: &[String]) -> Vec<&'a Agent> {
    let urgent = |a: &Agent| matches!(a.status, Status::NeedsPermission | Status::Error);
    let [starred, hidden] = [starred, hidden].map(|l| l.iter().map(String::as_str).collect::<HashSet<_>>());
    list.retain(|a| !hidden.contains(a.id.as_str()) || urgent(a));
    list.sort_by_key(|a| !starred.contains(a.id.as_str()));
    list.sort_by_key(|a| !urgent(a));
    list
}

pub fn grouped<'a>(subs: &Subs<'a>, list: &[&'a Agent], rest: &[(&'a Path, Vec<&'a Old>)], tree: &Tree<'a>, query: &str, unfolded: &[String], collapsed: &HashSet<&Path>, cap: Option<usize>, order: &[PathBuf]) -> Vec<Row<'a>> {
    let (mut folders, mut chats): (Vec<&Path>, HashMap<&OsStr, Vec<&Agent>>) = Default::default();
    let left = |a: &&'a Agent| Some((tree.home(a), None)).filter(|h| h.0 != Path::new(TEMP) && tree.active.contains(a.id.as_str()));
    for (f, a) in list.iter().flat_map(|a| [Some((tree.place(a), Some(*a))), left(a)]).flatten().chain(rest.iter().map(|g| (g.0, None))) {
        chats.entry(f.as_os_str()).or_insert_with(|| {
            folders.push(f);
            Vec::new()
        }).extend(a);
    }
    let olds: HashMap<&OsStr, &[&Old]> = rest.iter().map(|g| (g.0.as_os_str(), &g.1[..])).collect();
    folders.sort_by_key(|f| (*f != Path::new(ACTIVE), *f == Path::new(TEMP), order.iter().position(|o| o == f).unwrap_or(usize::MAX)));
    let kids = |out: &mut Vec<Row<'a>>, id: &str| {
        for f in tree.kids.get(id).into_iter().flatten() {
            let open = !query.trim().is_empty() || unfolded.contains(&f.seat.key);
            out.push(Row::Folder(f.seat, f.chats.len() + f.olds.len(), !open));
            if open {
                out.extend(rows(subs, &f.chats, query, unfolded, cap.is_some()));
                out.extend(f.olds.iter().map(|o| Row::Old(o)));
            }
        }
    };
    let mut out = Vec::new();
    for f in folders {
        let (group, old) = (&chats[f.as_os_str()], olds.get(f.as_os_str()).copied().unwrap_or_default());
        let total = group.len() + old.len();
        let shut = collapsed.contains(f);
        out.push(Row::Group(f, total, shut));
        if !shut {
            let key = f.to_str().unwrap_or_default();
            let n = cap.filter(|_| f != Path::new(ACTIVE) && query.trim().is_empty() && !unfolded.iter().any(|u| u == key)).map_or(total, |n| n.min(total));
            let ours = n.min(group.len());
            for a in &group[..ours] {
                out.extend(rows(subs, &[*a], query, unfolded, cap.is_some()));
                kids(&mut out, &a.id);
            }
            for o in &old[..n - ours] {
                out.push(Row::Old(o));
                kids(&mut out, &o.id);
            }
            if n < total {
                out.push(Row::More(key, total - n));
            }
        }
    }
    out
}

fn group_real(config: &Config, folder: &Path) -> String {
    config.projects.iter().find(|p| p.folder == folder && !p.name.is_empty()).map(|p| p.name.clone()).or_else(|| crate::config::folder_name(folder)).unwrap_or_else(|| "No folder".into())
}

pub(super) fn group_name(config: &Config, folder: &Path) -> String {
    let project = config.projects.iter().find(|p| p.folder == folder && !p.name.is_empty());
    match project {
        _ if MADE_UP.map(Path::new).contains(&folder) => group_real(config, folder),
        Some(p) => crate::privacy::project(&p.name).into_owned(),
        None => crate::config::folder_shown(folder).unwrap_or_else(|| "No folder".into()),
    }
}

fn pick(picked: &mut Vec<String>, anchor: &mut Option<String>, order: &[&str], id: &str, ctrl: bool, shift: bool) {
    let at = |k: &str| order.iter().position(|o| *o == k);
    match anchor.as_deref().and_then(at).zip(at(id)).filter(|_| shift) {
        Some((a, b)) => {
            let span = order[a.min(b)..=a.max(b)].iter().map(|s| s.to_string());
            if !ctrl {
                picked.clear();
            }
            for s in span {
                if !picked.contains(&s) {
                    picked.push(s);
                }
            }
        }
        None => {
            flip(picked, id);
            *anchor = Some(id.into());
        }
    }
}

fn flip<T: PartialEq + ToOwned + ?Sized>(list: &mut Vec<T::Owned>, item: &T) {
    match list.iter().position(|x| x.borrow() == item) {
        Some(i) => _ = list.remove(i),
        None => list.push(item.to_owned()),
    }
}

pub fn deleted(total: usize, errors: &[&str], cloud: bool) -> (bool, String) {
    match (total, errors.first()) {
        (1, Some(e)) => (false, e.to_string()),
        (1, None) if cloud => (true, "Removed from the list: the session stays in its cloud".into()),
        (1, None) => (true, "Moved the session to the Recycle Bin".into()),
        (_, None) => (true, format!("Moved {} to the Recycle Bin", plural(total, "session"))),
        (_, Some(e)) => (false, format!("Deleted {} of {total}: {e}", total - errors.len())),
    }
}

fn cards_file() -> Option<std::path::PathBuf> {
    crate::config::own_file("cards.json")
}

fn load_cards() -> Value {
    cards_file().and_then(|f| crate::config::read_kept(&f, |t| serde_json::from_str::<Value>(t).is_ok_and(|v| v.is_object()))).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn save_cards(cards: &Value) {
    if let Some(f) = cards_file() {
        crate::config::save_whole(&f, &cards.to_string());
    }
}

fn pair(v: &Value) -> Option<Vec2> {
    let a = v.as_array()?;
    Some(Vec2::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)).filter(|p| p.is_finite())
}

fn folder(a: &Agent) -> String {
    crate::config::folder_shown(&a.home).unwrap_or_default()
}

fn urgency(s: Status) -> u8 {
    match s {
        Status::NeedsPermission => 0,
        Status::Working => 1,
        Status::Waiting => 2,
        Status::Error => 3,
        Status::Done => 4,
    }
}

/// Root sessions that match `query` in their title, folder or model, in the order `sort` names.
pub fn listed<'a>(store: &'a Store, query: &str, sort: usize, now: SystemTime) -> Vec<&'a Agent> {
    let q = query.trim().to_lowercase();
    let above: HashSet<&str> = store.agents.iter().filter(|s| !q.is_empty() && matches(s, &q)).filter_map(|s| s.parent.as_deref()).collect();
    let mut list: Vec<&Agent> = store
        .agents
        .iter()
        .filter(|a| a.parent.is_none())
        .filter(|a| matches(a, &q) || above.contains(a.id.as_str()))
        .collect();
    let recent = |a: &Agent| std::cmp::Reverse((a.ended.unwrap_or(now), a.started));
    match SORTS[sort] {
        "Status" => list.sort_by_key(|a| (urgency(a.status), recent(a))),
        "Name" => list.sort_by_key(|a| a.title.to_lowercase()),
        "Folder" => list.sort_by_key(|a| (crate::config::folder_name(&a.home).unwrap_or_default().to_lowercase(), recent(a))),
        _ => list.sort_by_key(|a| recent(a)),
    }
    list.sort_by_key(|a| !matches!(a.status, Status::NeedsPermission | Status::Error));
    list
}

pub fn old_names(o: &Old, each: &mut dyn FnMut(Name)) {
    each(Name::Text(Kind::Chat, &o.id, &o.title));
    [&o.home, &o.folder].into_iter().for_each(|f| each(Name::Dir(f)));
}

fn hit_names(h: &Hit, each: &mut dyn FnMut(Name)) {
    each(Name::Text(Kind::Chat, &h.id, &h.title));
    each(Name::Dir(&h.folder));
}

impl Sessions {
    pub fn names(&self, each: &mut dyn FnMut(Name)) {
        self.olds.iter().for_each(|o| old_names(o, each));
        self.kept.iter().for_each(|h| hit_names(h, each));
        self.found.iter().for_each(|f| lock(f).hits.iter().for_each(|h| hit_names(h, each)));
    }

    pub fn new(ui: &mut Ui) -> Self {
        Sessions {
            open: false,
            pinned: false,
            rect: None,
            input: ui.new_input(),
            searching: false,
            sort: 0,
            sel: 0,
            scroll: Scroll::default(),
            offset: Vec2::ZERO,
            grab: None,
            handle: Rect::default(),
            size: Vec2::ZERO,
            resize: None,
            folded: false,
            pull: Vec2::ZERO,
            name: {
                let name = ui.new_input();
                ui.inputs[name].names = true;
                name
            },
            renaming: None,
            removing: None,
            did: None,
            show_archived: false,
            picked: Vec::new(),
            anchor: None,
            bulk: None,
            collapsed: Vec::new(),
            unfolded: Vec::new(),
            messaging: None,
            unsent: Default::default(),
            held: None,
            relay: None,
            asked: String::new(),
            kept: Vec::new(),
            found: None,
            find: None,
            dock: None,
            shown: 0.0,
            fresh: None,
            plus: None,
            press: None,
            drag: None,
            dropped: None,
            olds: Arc::default(),
            nest: Default::default(),
            births: Vec::new(),
            scan: None,
            scanned: None,
            loaded: false,
            group_press: None,
            group_drag: None,
            group_menu: None,
            menu: None,
            import: None,
            restage: false,
            ran: HashMap::default(),
            laid: None,
            settled: (0, f32::NEG_INFINITY),
            cards: json!({}),
        }
        .restored(load_cards())
    }

    fn flip_group(&mut self, f: &Path) {
        flip(&mut self.collapsed, f);
        if !nest::closed(&self.collapsed, f) {
            self.unfolded.retain(|key| f.to_str() != Some(key));
        }
    }

    pub fn modes(&self) -> std::collections::HashMap<String, String> {
        self.pairs("modes")
    }

    pub fn logins(&self) -> std::collections::HashMap<String, String> {
        self.pairs("logins")
    }

    fn pairs(&self, kind: &str) -> std::collections::HashMap<String, String> {
        let text = |v: &Value| v.as_str().map(String::from);
        self.cards[kind].as_array().into_iter().flatten().filter_map(|p| Some((text(&p[0])?, text(&p[1])?))).collect()
    }

    fn keep_pair(&mut self, kind: &str, id: &str, value: &str) {
        let mut list = self.cards[kind].as_array().cloned().unwrap_or_default();
        list.retain(|p| p[0] != id);
        list.push(json!([id, value]));
        let over = list.len().saturating_sub(1000);
        self.cards[kind] = list.split_off(over).into();
        save_cards(&self.cards);
    }

    pub fn keep_login(&mut self, id: &str, key: &str) {
        self.keep_pair("logins", id, key);
    }

    pub fn keep_mode(&mut self, id: &str, mode: &str) {
        self.keep_pair("modes", id, mode);
    }

    pub fn roles(&self) -> std::collections::HashMap<String, (String, String)> {
        let text = |v: &Value| v.as_str().map(String::from);
        self.cards["roles"].as_array().into_iter().flatten().filter_map(|r| Some((text(&r[0])?, (text(&r[1])?, text(&r[2])?)))).collect()
    }

    pub fn keep_role(&mut self, id: &str, role: &str, told: &str) {
        let mut list = self.cards["roles"].as_array().cloned().unwrap_or_default();
        let had = list.len();
        list.retain(|r| r[0] != id);
        if role.is_empty() && told.is_empty() && list.len() == had {
            return;
        }
        if !(role.is_empty() && told.is_empty()) {
            list.push(json!([id, role, told]));
        }
        let over = list.len().saturating_sub(1000);
        self.cards["roles"] = list.split_off(over).into();
        save_cards(&self.cards);
    }

    pub fn goals(&self) -> std::collections::HashMap<String, crate::goal::Goal> {
        self.cards["goals"].as_array().into_iter().flatten().filter_map(|g| Some((g[0].as_str()?.to_string(), crate::goal::Goal::load(&g[1])?))).collect()
    }

    pub fn keep_goal(&mut self, id: &str, goal: Option<Value>) {
        let mut list = self.cards["goals"].as_array().cloned().unwrap_or_default();
        list.retain(|g| g[0] != id);
        list.extend(goal.map(|g| json!([id, g])));
        let over = list.len().saturating_sub(300);
        self.cards["goals"] = list.split_off(over).into();
        save_cards(&self.cards);
    }

    fn restored(mut self, cards: Value) -> Self {
        let v = &cards["sessions"];
        self.offset = pair(&v["offset"]).unwrap_or_default().max(Vec2::ZERO);
        self.size = pair(&v["size"]).unwrap_or_default().max(Vec2::ZERO);
        self.folded = v["folded"].as_bool().unwrap_or_default();
        self.pinned = v["pinned"].as_bool().unwrap_or_default();
        self.open = self.pinned && v["open"].as_bool().unwrap_or_default();
        let names = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
        self.collapsed = names("collapsed").into_iter().map(PathBuf::from).collect();
        self.unfolded = names("unfolded");
        self.cards = cards;
        self
    }

    fn layout(&self) -> Option<Value> {
        (self.grab.is_none() && self.resize.is_none()).then(|| json!({"offset": [self.offset.x, self.offset.y], "size": [self.size.x, self.size.y], "folded": self.folded, "pinned": self.pinned, "open": self.open && self.pinned, "collapsed": self.collapsed.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>(), "unfolded": &self.unfolded[self.unfolded.len().saturating_sub(300)..]}))
    }

    pub fn chat_size(&self, id: &str) -> Vec2 {
        self.cards["chats"].as_array().and_then(|l| l.iter().find(|c| c[0] == id)).and_then(|c| pair(&c[1])).unwrap_or_default()
    }

    pub fn pinned_chats(&self) -> Vec<String> {
        self.cards["pinned"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
    }

    pub fn keep_pinned(&mut self, ids: &[&str]) {
        if self.pinned_chats() != ids {
            self.cards["pinned"] = ids.into();
            save_cards(&self.cards);
        }
    }

    pub fn grid(&self) -> Vec<Vec<String>> {
        let column = |c: &Value| c.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
        self.cards["grid"].as_array().into_iter().flatten().map(column).collect()
    }

    pub fn keep_grid(&mut self, grid: &[Vec<String>]) {
        if self.grid() != grid {
            self.cards["grid"] = json!(grid);
            save_cards(&self.cards);
        }
    }

    pub fn widths(&self) -> Option<[f32; 2]> {
        let w = &self.cards["console"];
        Some([w[0].as_f64()? as f32, w[1].as_f64()? as f32])
    }

    pub fn vault_view(&self) -> Value {
        self.cards["vault"].clone()
    }

    pub fn keep_vault(&mut self, view: Value) {
        self.cards["vault"] = view;
        save_cards(&self.cards);
    }

    pub fn keep_widths(&mut self, widths: [f32; 2]) {
        if self.widths() != Some(widths) {
            self.cards["console"] = json!(widths);
            save_cards(&self.cards);
        }
    }

    pub fn sides(&self) -> Vec<(&'static str, f32)> {
        let mut found: Vec<(&'static str, f32)> = Vec::new();
        for v in self.cards["sides"].as_array().into_iter().flatten() {
            let share = v[1].as_f64().unwrap_or(1.0) as f32;
            if let Some(kind) = super::bar::SIDE_KINDS.into_iter().find(|k| v[0] == *k && !found.iter().any(|f| f.0 == *k)) {
                found.push((kind, if share.is_finite() && share > 0.0 { share } else { 1.0 }));
            }
        }
        found
    }

    pub fn keep_sides(&mut self, sides: &[(&'static str, f32)]) {
        if self.sides() != sides {
            self.cards["sides"] = json!(sides);
            save_cards(&self.cards);
        }
    }

    pub fn keep_chat_size(&mut self, id: &str, grow: Vec2) {
        let mut list = self.cards["chats"].as_array().cloned().unwrap_or_default();
        list.retain(|c| c[0] != id);
        list.push(json!([id, [grow.x, grow.y]]));
        let over = list.len().saturating_sub(CHAT_SIZES);
        self.cards["chats"] = list.split_off(over).into();
        save_cards(&self.cards);
    }

    pub fn searching(&self) -> bool {
        self.open && (self.searching || self.renaming.is_some() || self.messaging.is_some())
    }

    pub fn toggle(&mut self, ui: &mut Ui) {
        self.open = !self.open;
        self.searching = self.open;
        ui.set_input(self.input, "");
    }

    pub fn dismiss(&mut self) {
        self.open &= self.pinned;
        (self.searching, self.renaming, self.messaging) = (false, None, None);
    }

    pub fn hidden(&self, config: &Config) -> Vec<String> {
        if self.show_archived { Vec::new() } else { config.archived.iter().chain(&self.nest.1.away).cloned().collect() }
    }

    pub fn list<'a>(&self, store: &'a Store, config: &Config) -> Vec<&'a Agent> {
        shelved(listed(store, "", self.sort, SystemTime::now()), &config.starred, &self.hidden(config))
    }

    #[allow(clippy::too_many_arguments)]
    fn lay(&mut self, ui: &mut Ui, store: &Store, config: &mut Config, roots: &[PathBuf], query: &str, now: SystemTime, (docked, nested): (bool, bool), sign: u64, (was, open): (&[(PathBuf, String)], &[f32])) -> (Laid, Vec<f32>) {
        let hidden = self.hidden(config);
        let mut list = shelved(listed(store, query, self.sort, now), &config.starred, &hidden);
        self.picked.retain(|p| list.iter().any(|a| a.id == *p) || (nested && self.nest.1.away.contains(p)));
        if nested {
            self.settle(store, config, roots);
        }
        let olds = self.nest.1.clone();
        let known: HashSet<&str> = store.agents.iter().map(|a| a.id.as_str()).chain(hidden.iter().map(String::as_str)).collect();
        let q = query.trim().to_lowercase();
        let named = |f: &Path| q.is_empty() || group_real(config, f).to_lowercase().contains(&q);
        let wanted = |o: &Old, named: bool| !known.contains(o.id.as_str()) && (named || o.title.to_lowercase().contains(&q));
        let mut rest: Vec<(&Path, Vec<&Old>)> = olds.groups.iter().filter(|_| docked).map(|(f, all)| (f.as_path(), named(f), all)).map(|(f, named, all)| (f, all.iter().filter(|o| wanted(o, named)).collect::<Vec<_>>())).filter(|g| !g.1.is_empty()).collect();
        let kin: Vec<&Old> = olds.kin.iter().filter(|o| docked && wanted(o, named(&o.home))).collect();
        let seen = match self.found {
            Some(_) => list.iter().map(|a| a.id.clone()).chain(hidden.iter().cloned()).chain(rest.iter().flat_map(|g| &g.1).chain(&kin).map(|o| o.id.clone())).collect(),
            None => HashSet::default(),
        };
        let count = list.len() + rest.iter().map(|g| g.1.len()).sum::<usize>() + kin.len();
        let none = list.is_empty();
        let subs = subs(store);
        let mut tree = if nested { nest::arrange(&olds, &mut list, &mut rest, kin) } else { Tree::default() };
        let busy: Vec<String> = list.iter().filter(|a| a.busy() || subs.get(a.id.as_str()).is_some_and(|s| s.iter().any(|s| s.busy()))).map(|a| a.id.clone()).collect();
        self.ran.extend(busy.iter().map(|id| (id.clone(), ui.time)));
        tree.active = list.iter().filter(|a| nested && self.ran.contains_key(&a.id)).map(|a| a.id.as_str()).collect();
        let (mut met, mut shut): (HashSet<&OsStr>, HashSet<&Path>) = Default::default();
        let (mut folders, mut opens): (Vec<(PathBuf, String)>, Vec<f32>) = Default::default();
        let shelves = if nested && !self.show_archived { self.shelves(store, config, &olds, &q, docked, now) } else { Vec::new() };
        let shelf = (!shelves.is_empty()).then_some(Path::new(ARCHIVED));
        for f in list.iter().filter(|_| nested).flat_map(|a| [tree.place(a), tree.home(a)]).chain(rest.iter().map(|g| g.0)).chain(shelf) {
            if met.insert(f.as_os_str()) {
                let closed = nest::closed(&self.collapsed, f) && (shelf != Some(f) || q.is_empty());
                let key = format!("fold:{}", f.to_string_lossy());
                let t = match was.iter().position(|w| w.0 == f) {
                    Some(i) => open[i],
                    None => ui.transition(&key, !closed, super::anim::BASE),
                };
                if closed && t <= 0.0 {
                    shut.insert(f);
                }
                folders.push((f.into(), key));
                opens.push(t);
            }
        }
        let items = if nested { grouped(&subs, &list, &rest, &tree, query, &self.unfolded, &shut, docked.then_some(DOCK_ROWS), &config.folder_order) } else { rows(&subs, &list, query, &self.unfolded, false) };
        let mut slots = slots(store, &items);
        if shelf.is_some() {
            slots.retain(|s| !matches!(s, Slot::Group(f, 0, _) if config.archived_folders.iter().any(|a| f.starts_with(&a.0))));
            self.stored(&mut slots, store, &subs, &shelves, query, docked, shut.contains(Path::new(ARCHIVED)));
        }
        let put_away: HashSet<&str> = config.archived.iter().map(String::as_str).collect();
        let archived = store.agents.iter().filter(|a| put_away.contains(a.id.as_str()) && !olds.away.contains(&a.id)).count() + if docked { olds.away.len() } else { store.agents.iter().filter(|a| olds.away.contains(&a.id)).count() };
        let parts = parts(&folders, &opens, &self.collapsed, &self.ran);
        (Laid { sign, parts, at: ui.time, slots, folders, busy, seen, count, none, archived }, opens)
    }

    fn shelves<'a>(&self, store: &'a Store, config: &'a Config, olds: &'a Nest, q: &str, docked: bool, now: SystemTime) -> Vec<nest::Shelf<'a>> {
        let urgent = |a: &Agent| matches!(a.status, Status::NeedsPermission | Status::Error);
        let named = |f: &Path| group_real(config, f).to_lowercase().contains(q);
        let chats: Vec<&Agent> = listed(store, q, self.sort, now).into_iter().filter(|a| olds.away.contains(&a.id) && !urgent(a)).collect();
        let known: HashSet<&str> = store.agents.iter().map(|a| a.id.as_str()).collect();
        let wanted = |o: &&Old| docked && olds.away.contains(&o.id) && !known.contains(o.id.as_str()) && (q.is_empty() || named(&o.home) || o.title.to_lowercase().contains(q));
        let past: Vec<&Old> = olds.groups.iter().flat_map(|g| &g.1).chain(&olds.kin).filter(wanted).collect();
        let mut out = olds.shelves(&config.archived_folders, &chats, &past);
        out.retain(|s| q.is_empty() || !s.1.is_empty());
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn stored(&self, out: &mut Vec<Slot>, store: &Store, subs: &Subs, shelves: &[nest::Shelf], query: &str, docked: bool, shut: bool) {
        let searching = !query.trim().is_empty();
        let count = |s: &(Vec<&Agent>, Vec<&Old>)| s.0.len() + s.1.len();
        let open = |key: &String| searching || self.unfolded.contains(key);
        out.push(Slot::Group(ARCHIVED.into(), shelves.iter().flat_map(|s| s.1.values()).map(count).sum(), shut));
        for (root, parts) in shelves.iter().filter(|_| !shut) {
            let top = nest::Seat::stored(root, "");
            let wide = open(&top.key);
            out.push(Slot::Folder(top, parts.values().map(count).sum(), !wide));
            for (sub, part) in parts.iter().filter(|_| wide) {
                let seat = nest::Seat::stored(root, sub);
                let (wide, all) = (sub.is_empty() || open(&seat.key), format!("{}\n\n", seat.key));
                if !sub.is_empty() {
                    out.push(Slot::Folder(seat, count(part), !wide));
                }
                let most = if !docked || open(&all) { usize::MAX } else { DOCK_ROWS };
                for a in part.0.iter().take(most).filter(|_| wide) {
                    out.extend(slots(store, &rows(subs, &[*a], query, &self.unfolded, docked)));
                }
                out.extend(part.1.iter().take(most.saturating_sub(part.0.len())).filter(|_| wide).map(|o| Slot::Old((*o).clone())));
                if wide && count(part) > most {
                    out.push(Slot::More(all, count(part) - most));
                }
            }
        }
    }

    fn settle(&mut self, store: &Store, config: &mut Config, roots: &[PathBuf]) {
        let sign = nest::sign(store, &self.olds, config);
        if self.nest.0 == sign {
            return;
        }
        let mut made: Vec<(String, String)> = serde_json::from_value(self.cards["made"].clone()).unwrap_or_default();
        let mut used: Vec<PathBuf> = serde_json::from_value(self.cards["used"].clone()).unwrap_or_default();
        let before = (made.clone(), used.clone());
        for (id, by) in &store.called {
            match made.iter_mut().find(|m| m.0 == *id) {
                Some(m) => m.1 = by.clone(),
                None => made.push((id.clone(), by.clone())),
            }
        }
        made.drain(..made.len().saturating_sub(MADE));
        let known: HashMap<String, String> = made.iter().cloned().collect();
        for f in nest::started(store, &known) {
            if !used.iter().any(|u| u == f) {
                used.push(f.into());
            }
        }
        used.drain(..used.len().saturating_sub(MADE));
        let nest = nest::nest(store, &self.olds, config, &known, &used);
        self.restage |= nest.away != self.nest.1.away;
        let live = |a: &&Agent| a.source == Source::External && a.ended.is_none() && !a.scripted && a.made_by.is_none() && crate::agents::acp::provider(&a.model).is_none();
        for a in store.agents.iter().filter(live).filter(|a| nest.away.contains(&a.id) && !self.nest.1.away.contains(&a.id) && !nest.under.contains_key(&a.id)) {
            let Some(at) = config.archived_folders.iter().filter(|f| a.home.starts_with(&f.0)).map(|f| UNIX_EPOCH + Duration::from_secs(f.1)).max() else { continue };
            let (tx, rx) = channel();
            let (search, id) = (roots.to_vec(), a.id.clone());
            let look = move || _ = tx.send(search.iter().find_map(|r| crate::agents::export::find_in(r, &id)).and_then(|p| p.metadata().ok()?.created().ok()));
            match roots.is_empty() {
                true => look(),
                false => _ = std::thread::spawn(look),
            }
            self.births.push((a.home.clone(), at, a.started, rx));
        }
        self.nest = (sign, Arc::new(nest));
        if before != (made.clone(), used.clone()) && !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed) {
            (self.cards["made"], self.cards["used"]) = (json!(made), json!(used));
            save_cards(&self.cards);
        }
    }

    pub fn escape(&mut self, ui: &mut Ui) {
        if self.renaming.take().is_some() || self.messaging.take().is_some() {
        } else if !self.picked.is_empty() {
            (self.picked, self.bulk) = (Vec::new(), None);
        } else if ui.inputs[self.input].text().is_empty() {
            (self.open, self.searching) = (self.open && self.dock.is_some(), false);
        } else {
            ui.set_input(self.input, "");
        }
    }

    /// The side list of sessions; returns the session the user opened.
    pub fn build(&mut self, ui: &mut Ui, store: &Store, panels: &[Rect], config: &mut Config, roots: &[PathBuf]) -> Option<String> {
        let pin_key = config.key("pin").to_string();
        let pin_key = pin_key.as_str();
        let (size, small, pad, row) = (ui.px(14.0), ui.px(12.0), ui.px(S16), ui.px(ROW_LIST));
        let (head_h, tall, glass) = (ui.px(ROW_HEAD), ui.px(ROW), ui.px(CARD_GLASS).round());
        let margin = ui.px(12.0);
        let asked = ui.inputs[self.input].text().trim().to_lowercase();
        if asked != self.asked {
            let deep = asked.chars().count() >= 2;
            self.kept = if deep { search::in_store(store, &asked) } else { Vec::new() };
            self.found = deep.then(|| search::start(roots.to_vec(), asked.clone()));
            self.asked = asked;
        }
        let e = super::anim::bezier(super::anim::EASE, ui.transition("sessions", self.open, if self.open { super::anim::BASE } else { super::anim::FAST }));
        if let Some(now) = self.layout().filter(|l| *l != self.cards["sessions"]) {
            self.cards["sessions"] = now;
            save_cards(&self.cards);
        }
        let last = self.rect.take();
        self.pull = Vec2::ZERO;
        let docked = self.dock.is_some() && config.layout == "console";
        if !roots.is_empty() && !cfg!(test) && self.scan.is_none() && self.scanned.is_none_or(|t| docked && ui.time - t > RESCAN) {
            (self.scan, self.scanned) = (Some(import::every(roots.to_vec(), config.providers.clone())), Some(ui.time));
        }
        if let Some(scan) = self.scan.clone() {
            let mut got = lock(&scan);
            let ready = got.1 || !self.loaded;
            if let Some(all) = got.0.take_if(|_| ready).filter(|all| *all != *self.olds) {
                self.olds = Arc::new(all);
            }
            if got.1 {
                (self.scan, self.loaded) = (None, true);
            }
        }
        self.shown = e;
        let glanced = glance(store, &self.olds, config);
        let due = self.settled.0 != glanced || (ui.time - self.settled.1).abs() >= RELAY;
        if due && (!config.archived_folders.is_empty() || !self.nest.1.away.is_empty()) {
            self.settle(store, config, roots);
            self.settled = (glance(store, &self.olds, config), ui.time);
        }
        self.births.retain(|(home, at, started, found)| {
            let born = match found.try_recv() {
                Err(TryRecvError::Empty) => return true,
                born => born.ok().flatten(),
            };
            if born.unwrap_or(*started) > *at + Duration::from_secs(1) && config.bring_back(home) {
                config.save();
            }
            false
        });
        if e <= 0.0 {
            self.searching = false;
            return None;
        }
        let query = ui.inputs[self.input].text();
        let now = SystemTime::now();
        let nested = docked || config.group_sessions;
        let mut h = super::hasher();
        (glanced, &query, docked, nested, self.sort, self.show_archived, self.found.is_some(), &self.unfolded, &self.collapsed).hash(&mut h);
        (&config.starred, &config.archived, &config.folder_order, &config.merged_folders).hash(&mut h);
        let sign = h.finish();
        let before = self.laid.take().unwrap_or_default();
        let mut open: Vec<f32> = before.folders.iter().map(|(f, key)| ui.transition(key, !nest::closed(&self.collapsed, f) || (f == Path::new(ARCHIVED) && !query.trim().is_empty()), super::anim::BASE)).collect();
        for id in before.busy.iter().filter(|_| before.sign == sign) {
            if let Some(t) = self.ran.get_mut(id) {
                *t = ui.time;
            }
        }
        self.ran.retain(|_, t| ui.time - *t < LINGER);
        let same = before.sign == sign && (ui.time - before.at).abs() < RELAY && self.picked.is_empty() && before.parts == parts(&before.folders, &open, &self.collapsed, &self.ran);
        let laid = if same {
            before
        } else {
            let (laid, now_open) = self.lay(ui, store, config, roots, &query, now, (docked, nested), sign, (&before.folders, &open));
            open = now_open;
            Arc::new(laid)
        };
        self.laid = Some(laid.clone());
        if self.picked.is_empty() {
            self.bulk = None;
        }
        let olds = self.nest.1.clone();
        let (mut hits, done) = self.found.as_ref().map_or((Vec::new(), true), |f| {
            let f = lock(f);
            (self.kept.iter().chain(&f.hits).cloned().collect::<Vec<_>>(), f.done)
        });
        if !hits.is_empty() {
            let mut seen: HashSet<&str> = laid.seen.iter().map(String::as_str).collect();
            let keep: Vec<bool> = hits.iter().map(|h| seen.insert(&h.id)).collect();
            let mut keep = keep.into_iter();
            hits.retain(|_| keep.next().unwrap_or_default());
        }
        let smooth = |t: f32| super::anim::bezier(super::anim::EASE, t);
        let (count, none, archived) = (laid.count, laid.none, laid.archived);
        let folds: HashMap<&OsStr, f32> = laid.folders.iter().zip(&open).map(|(f, t)| (f.0.as_os_str(), smooth(*t))).collect();
        let mut items = laid.rows(store);
        if docked && !self.loaded && !roots.is_empty() && !cfg!(test) {
            items.push(Row::Label("Loading past sessions…", true));
        }
        if self.found.is_some() {
            let label = match (done, hits.is_empty()) {
                (false, _) => "Searching transcripts…",
                (true, false) => "In transcripts",
                (true, true) if none => "No sessions or transcripts match",
                _ => "No other matches in transcripts",
            };
            items.push(Row::Label(label, !done));
            items.extend(hits.iter().map(Row::Found));
        }
        let width = ui.px(316.0).min(ui.size.x * 0.4);
        let bar = if self.picked.is_empty() { 0.0 } else { tall + ui.px(S4) };
        let frame = glass + head_h + tall + ui.px(S8) + pad;
        let fits = frame + items.len().max(1) as f32 * row + bar;
        let cursor = ui.input.cursor;
        if cursor.is_some_and(|c| panels.iter().any(|r| r.contains(c))) || !self.open {
            ui.input.cursor = None;
        }
        let (head_h, least, most) = (head_h + glass * 2.0, Vec2::new(ui.px(276.0), frame + row), Vec2::new(ui.size.x - margin * 2.0, ui.size.y - ui.px(110.0)));
        let near = ui.input.cursor.zip(last).filter(|(c, r)| self.grab.is_none() && !docked && r.contains(*c)).map_or(Vec2::ZERO, |(c, r)| edge_at(ui, r, c));
        match (self.resize, ui.input.cursor, last) {
            (Some((dir, from, start, offset)), Some(c), _) if ui.input.down => {
                let pulled = dir * (c - from);
                self.folded &= dir.y == 0.0 || pulled.y < ui.px(4.0);
                let to = (start + pulled).min(most).max(least);
                if dir.x != 0.0 {
                    self.size.x = to.x;
                }
                if dir.y != 0.0 && !self.folded {
                    self.size.y = to.y;
                }
                let moved = Vec2::new(if dir.x < 0.0 { to.x - start.x } else { 0.0 }, if dir.y < 0.0 && !self.folded { to.y - start.y } else { 0.0 });
                self.offset = offset - moved;
            }
            (Some(_), ..) if !ui.input.down => self.resize = None,
            (None, Some(c), Some(r)) if ui.input.pressed && near != Vec2::ZERO => self.resize = Some((near, c, Vec2::new(r.w, r.h), self.offset)),
            _ => {}
        }
        self.pull = self.resize.map_or(near, |r| r.0);
        match (self.grab, ui.input.cursor) {
            (Some(grab), Some(c)) if ui.input.down => self.offset = c - grab,
            (None, Some(c)) if ui.input.pressed && self.resize.is_none() && !docked && self.handle.contains(c) => self.grab = Some(c - self.offset),
            (Some(_), _) if !ui.input.down => self.grab = None,
            _ => {}
        }
        let folded = self.folded && !docked;
        let fold = super::anim::bezier(super::anim::EASE, ui.transition("sessions-fold", !folded, super::anim::SLOW));
        let w = if self.size.x > 0.0 { self.size.x.min(most.x).max(least.x) } else { width };
        let full = (if self.size.y > 0.0 { self.size.y } else { fits }).min(most.y).max(row * 3.0);
        let h = (head_h + (full - head_h) * fold).round();
        let home = Vec2::new(margin, ui.px(40.0));
        let at = (home + self.offset).min(Vec2::new(ui.size.x - w - margin, ui.size.y - ui.px(88.0) - h)).max(home).round();
        self.offset = at - home;
        let rect = Rect::new(at.x - (1.0 - e) * ui.px(24.0), at.y, w, h);
        let rect = self.dock.map_or(rect, |d| rect.toward(&Rect { x: d.x - (1.0 - e) * (d.w + d.x), ..d }, ui.flat));
        self.rect = Some(rect);
        let (alpha, first) = (ui.alpha, ui.access.len());
        ui.alpha *= e;
        ui.panel(rect, ui.px(ROUND_CARD), e);
        let inner = Rect::new(rect.x + pad, rect.y + glass, rect.w - pad * 2.0, rect.h - glass - pad);

        let head = Rect { h: ui.px(ROW_HEAD), ..inner };
        ui.text_in("Sessions", head, size, TEXT, Font::Title, Some(inner));
        let title_w = ui.measure("Sessions", size, Font::Title);
        let total = ui.count_n("sessions:count", count);
        ui.text_in(&total.to_string(), Rect { x: head.x + title_w + ui.px(8.0), ..head }, size, DIM, Font::Title, Some(inner));
        let label = SORTS[self.sort];
        let cw = ui.measure(label, small, Font::Text) + ui.px(16.0);
        let chevron = Rect::new(head.x + head.w - ui.px(26.0), head.y + ui.px(S8), ui.px(28.0), head.h - ui.px(S16));
        let pin = Rect { x: chevron.x - ui.px(30.0), ..chevron };
        if !docked {
            if ui.button(chevron) {
                self.folded = !self.folded;
            }
            let fold_verb = if self.folded { "Show" } else { "Hide" };
            ui.morph("fold:sessions", (CHEVRON_DOWN, DIM), (CHEVRON_UP, DIM), !self.folded, chevron, small);
            ui.hint(chevron, &format!("{fold_verb} the list"));
            ui.describe("sessions-fold", Role::Button, format!("{fold_verb} the session list"), chevron);
            if ui.button(pin) | (self.searching && shortcut(ui, pin_key)) {
                self.pinned = !self.pinned;
            }
            ui.pin("pin:sessions", self.pinned, pin, small);
            let verb = if self.pinned { "Unpin" } else { "Pin" };
            ui.hint(pin, &format!("{verb} session list ({pin_key})"));
            let node = ui.access.len();
            ui.describe("sessions-pin", Role::Button, format!("{verb} the session list so a click elsewhere keeps it open, {pin_key}"), pin);
            ui.access[node].value = self.pinned.then(|| "pinned".into());
        }
        let chip = Rect::new(if docked { head.x + head.w } else { pin.x - ui.px(S8) } - cw, head.y + ui.px(S8), cw, head.h - ui.px(S16));
        ui.fill(chip, ui.px(ROUND), KEY);
        ui.button(chip);
        if ui.clicked(ui.reach(chip)) {
            self.sort = (self.sort + 1) % SORTS.len();
        }
        ui.text_in(label, Rect { x: chip.x + ui.px(8.0), ..chip }, small, TEXT, Font::Text, Some(inner));
        ui.hint(ui.reach(chip), "Click to change the order");
        ui.describe("sessions-sort", Role::Button, format!("Sorted by {label}"), ui.reach(chip));
        self.handle = Rect::new(rect.x, rect.y, chip.x - rect.x, head_h);

        let field = Rect::new(inner.x, head.y + head.h, inner.w - (tall + ui.px(S4)) * if docked { 1.0 } else { 2.0 }, tall);
        if folded || field.y + tall + pad > rect.y + rect.h {
            self.searching &= !folded;
            (ui.alpha, ui.input.cursor) = (alpha, cursor);
            return None;
        }
        ui.alpha *= fold;
        let group = Rect::new(field.x + field.w + ui.px(S4), field.y, tall, tall);
        let shelf = if docked { group } else { Rect { x: group.x + tall + ui.px(S4), ..group } };
        let toggles = [
            (group, FOLDER, config.group_sessions || docked, "sessions-group", "Group by project".to_string(), "Group the sessions under their project folders".to_string()),
            (shelf, VIEW, self.show_archived, "sessions-archived", if self.show_archived { format!("Hide archived sessions ({archived})") } else { format!("Show archived sessions ({archived})") }, format!("{} the {} in the list and the scene", if self.show_archived { "Hide" } else { "Show" }, plural(archived, "archived session"))),
        ];
        for (i, (at, icon, on, key, tip, said)) in toggles.into_iter().enumerate().skip(docked as usize) {
            if ui.button(at) {
                if i == 0 {
                    config.group_sessions ^= true;
                    config.save();
                } else {
                    self.show_archived ^= true;
                    self.did = Some(Did::Hidden);
                }
            }
            let w = ui.measure(icon, small, Font::Icon);
            ui.text_in(icon, Rect { x: (at.x + (at.w - w) * 0.5).round(), ..at }, small, if on { TEXT } else { DIM }, Font::Icon, Some(inner));
            ui.hint(at, &tip);
            let node = ui.access.len();
            ui.describe(key, Role::Button, said, at);
            ui.access[node].value = Some(if on { "on" } else { "off" }.into());
        }
        ui.fill(field, ui.px(ROUND), if self.searching { HOVER } else { KEY });
        let icon_w = ui.measure(SEARCH, small, Font::Icon) + ui.px(8.0);
        ui.text_in(SEARCH, Rect { x: field.x + ui.px(8.0), ..field }, small, DIM, Font::Icon, Some(field));
        let clear = Rect::new(field.x + field.w - tall, field.y, tall, tall);
        let text = Rect::new(field.x + ui.px(8.0) + icon_w, field.y + ((tall - (size * LINE).round()) * 0.5).round(), field.w - icon_w - ui.px(S8) - tall, (size * LINE).round());
        if !query.is_empty() {
            if ui.button(clear) {
                ui.set_input(self.input, "");
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: (clear.x + (clear.w - w) * 0.5).round(), ..clear }, small, DIM, Font::Icon, Some(field));
            ui.hint(clear, "Clear the search");
            ui.describe("sessions-clear", Role::Button, "Clear the search", clear);
        }
        if ui.input.pressed {
            self.searching = ui.hovered(field) || (self.searching && ui.hovered(rect));
        }
        let order: Vec<&str> = items.iter().filter_map(|r| if let Row::Session(a) = r { Some(a.id.as_str()) } else { None }).collect();
        let mut opened = None;
        let mut heads: Vec<(PathBuf, Rect)> = Vec::new();
        if self.searching {
            if let Some(i) = self.held.as_ref().filter(|k| items.get(self.sel).and_then(Row::key).as_ref() != Some(k)).and_then(|k| items.iter().position(|r| r.key().as_ref() == Some(k))) {
                self.sel = i;
            }
            if let Some(i) = ui.ring.as_deref().and_then(|k| k.strip_prefix("session:")).and_then(|id| items.iter().position(|r| matches!(r, Row::Session(a) if a.id == id))) {
                self.sel = i;
            }
            if query.is_empty() && shortcut(ui, "Ctrl+A") {
                (self.picked, self.bulk) = (order.iter().map(|id| id.to_string()).collect(), None);
            }
            if !self.picked.is_empty() && ui.inputs[self.input].at_end() && ui.key(NamedKey::Delete) {
                self.confirm_bulk(ui.time, true);
            }
            if let Some(Row::Session(a)) = items.get(self.sel) {
                if ui.key(NamedKey::F2) {
                    (self.renaming, self.searching, self.removing, ui.ring) = (Some(a.id.clone()), false, None, None);
                    ui.set_input(self.name, if crate::privacy::on() { "" } else { &a.title });
                } else if ui.inputs[self.input].at_end() && ui.key(NamedKey::Delete) {
                    let again = self.removing.as_ref().is_some_and(|(id, t, _)| *id == a.id && ui.time - t < CONFIRM_SECS);
                    (self.did, self.removing) = if again { (Some(Did::Delete(vec![a.id.clone()])), None) } else { (None, Some((a.id.clone(), ui.time, true))) };
                }
            }
            let step = ui.key(NamedKey::ArrowDown) as isize - ui.key(NamedKey::ArrowUp) as isize;
            let next = |i: usize| i.saturating_add_signed(step).min(items.len().saturating_sub(1));
            let to = next(self.sel);
            self.sel = match items.get(to) {
                Some(Row::Label(..)) if next(to) != to => next(to),
                Some(Row::Label(..)) => self.sel,
                _ => to,
            };
            if ui.key(NamedKey::Enter) {
                match items.get(self.sel) {
                    Some(Row::Sub(s)) if ui.input.mods.shift_key() && relay::able(store, s).is_ok() => {
                        (self.messaging, self.searching) = (Some(s.id.clone()), false);
                        ui.set_input(self.name, self.unsent.get(&s.id).map_or("", String::as_str));
                    }
                    Some(Row::Session(a) | Row::Sub(a)) => opened = Some(a.id.clone()),
                    Some(Row::More(p, _)) => self.unfolded.push(p.to_string()),
                    Some(Row::Found(h)) => self.find = Some((h.id.clone(), self.asked.clone())),
                    Some(Row::Old(o)) => self.import = Some((*o).clone()),
                    Some(Row::Group(f, ..)) => self.flip_group(f),
                    Some(Row::Folder(s, ..)) => flip(&mut self.unfolded, &s.key),
                    Some(Row::Label(..)) | None => {}
                }
            }
            ui.input_field(self.input, text, size);
        } else {
            ui.input_text(self.input, text, size);
        }
        if query.is_empty() {
            let ghost = ui.fit("Search sessions and transcripts", size, Font::Text, text.w + tall - ui.caret_room() - ui.px(8.0));
            ui.text_in(&ghost, Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        }
        let access = ui.access.len();
        ui.describe("sessions-search", Role::SearchInput, "Search sessions and what was said in every transcript", field);
        ui.access[access].value = Some(query.clone());
        let asked = ui.inputs[self.input].text() != query;
        if asked {
            self.sel = 0;
        }
        self.sel = self.sel.min(items.len().saturating_sub(1));
        if matches!(items.get(self.sel), Some(Row::Label(..))) && self.sel + 1 < items.len() {
            self.sel += 1;
        }
        self.held = items.get(self.sel).filter(|_| self.searching && !asked).and_then(Row::key);

        let top = field.y + tall + ui.px(S8);
        let view = Rect::new(inner.x - ui.px(S8), top, inner.w + ui.px(S16), inner.y + inner.h - top - bar);
        let (ctrl, shift) = (ui.input.mods.control_key(), ui.input.mods.shift_key());
        let row_alpha = ui.alpha;
        let side = ui.px(28.0);
        let mut grow = Vec::with_capacity(items.len());
        let mut deep = vec![0u8; items.len()];
        let (mut left, mut opening, mut host) = (0, 1.0, 1.0);
        let (mut shelf, mut wide) = (None, 1.0);
        let (mut fold, mut nth, mut sub, mut more, mut chat, mut spread, mut under) = (1.0, 0, 0, 1.0, 1.0, 1.0, "");
        for (i, item) in items.iter_mut().enumerate() {
            let mut lit = |key: &str, on: bool| smooth(ui.transition(&format!("unfold:{key}"), on, super::anim::BASE));
            deep[i] = match item {
                Row::Session(_) | Row::Old(_) if left > 0 => {
                    left -= 1;
                    1 + shelf.unwrap_or(0)
                }
                Row::Sub(_) if i > 0 => deep[i - 1],
                Row::More(key, _) if i > 0 && (*key == under || shelf.is_some()) => deep[i - 1],
                Row::Folder(s, ..) if s.shelf().is_some_and(|f| !f.1.is_empty()) => 1,
                _ => 0,
            };
            grow.push(match item {
                Row::Folder(s, _, shut) if let Some((_, sub)) = s.shelf() => {
                    let base = if sub.is_empty() { fold } else { wide };
                    opening = base * lit(&s.key, !*shut);
                    (left, host, shelf) = (usize::MAX, 1.0, Some(!sub.is_empty() as u8));
                    if sub.is_empty() {
                        wide = opening;
                    }
                    base
                }
                Row::Folder(s, n, shut) => {
                    opening = lit(&s.key, !*shut);
                    left = if *shut { 0 } else { *n };
                    host
                }
                Row::Session(Agent { id, .. }) | Row::Old(Old { id, .. }) if deep[i] > 0 => {
                    (sub, under) = (0, id.as_str());
                    spread = if self.unfolded.contains(id) { lit(id, true) } else { 1.0 };
                    chat = host * opening;
                    chat
                }
                Row::Group(f, _, closed) => {
                    *closed = nest::closed(&self.collapsed, f) && (*f != Path::new(ARCHIVED) || query.trim().is_empty());
                    (left, shelf) = (0, None);
                    let key = f.to_str().unwrap_or_default();
                    (fold, nth) = (folds.get(f.as_os_str()).copied().unwrap_or(1.0), 0);
                    more = if self.unfolded.iter().any(|u| u == key) { lit(key, true) } else { 1.0 };
                    1.0
                }
                Row::Session(a) => {
                    (nth, sub, under) = (nth + 1, 0, a.id.as_str());
                    spread = if self.unfolded.contains(&a.id) { lit(&a.id, true) } else { 1.0 };
                    chat = fold * if docked && nth > DOCK_ROWS { more } else { 1.0 };
                    host = chat;
                    chat
                }
                Row::Old(_) => {
                    (nth, sub, under) = (nth + 1, 0, "");
                    chat = fold * if nth > DOCK_ROWS { more } else { 1.0 };
                    host = chat;
                    chat
                }
                Row::Sub(_) => {
                    sub += 1;
                    chat * if docked || sub >= SUBS { spread } else { 1.0 }
                }
                Row::More(key, _) => {
                    lit(key, false);
                    if *key == under { chat } else if shelf.is_some() { opening } else { fold }
                }
                _ => 1.0,
            });
        }
        let rows = grow.iter().sum::<f32>() * row;
        let mut y = ui.scroll_top(&mut self.scroll, view, if rows > view.h { rows + side + ui.px(S8) } else { rows });
        let back = BackToTop::new(ui, &self.scroll, view, "sessions-top");
        let on_back = back.hovered(ui);
        if items.is_empty() {
            ui.text_in(if query.is_empty() { "No sessions yet" } else { "No sessions match" }, Rect { x: view.x + ui.px(8.0), h: row, ..view }, size, DIM, Font::Text, Some(view));
        }
        let mut group = Path::new("");
        for (i, entry) in items.iter().enumerate() {
            if let Row::Group(f, ..) = entry {
                group = f;
            }
            ui.alpha = row_alpha * grow[i] * grow[i];
            let r = Rect::new(view.x, y, view.w, (row * grow[i]).round());
            y += r.h;
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let hot = ui.hovered(shown) && !on_back;
            let chosen = matches!(entry, Row::Session(a) if self.picked.contains(&a.id));
            if chosen {
                ui.fill(shown, ui.px(ROUND), SELECTED);
            }
            if (hot || (self.searching && i == self.sel)) && !matches!(entry, Row::Label(..)) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let dent = if nested && matches!(entry, Row::Session(_) | Row::Sub(_) | Row::More(..) | Row::Old(_) | Row::Folder(..)) { ui.px(S16) + ui.px(S24) * f32::from(deep[i]) } else { 0.0 };
            let line = Rect { x: r.x + ui.px(8.0) + dent, w: r.w - ui.px(16.0) - dent, ..r };
            let picked = ui.clicked(shown) && !on_back && self.pull == Vec2::ZERO;
            let a = match *entry {
                Row::Session(a) => a,
                Row::Sub(s) => {
                    let line = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24), ..line };
                    mark(ui, s.status, line, view);
                    let titled = crate::privacy::chat(&s.id, &relay::clean(&s.title, relay::NAME)).into_owned();
                    let name = if titled.is_empty() { "Subagent" } else { titled.as_str() };
                    let state = status_word(s.status);
                    let state = state.as_str();
                    let took = if s.busy() { now.duration_since(s.started).map_or(0, |d| d.as_millis() as u64) } else { s.duration_ms };
                    let took = if took > 0 { duration(took) } else { String::new() };
                    let (writable, writing, to) = (relay::able(store, s), self.messaging.as_deref() == Some(s.id.as_str()), crate::privacy::chat(&s.id, &relay::name(s)).into_owned());
                    let offer = hot && writable.is_ok() && !writing;
                    let send = Rect::new(line.x + line.w - ui.px(S24), r.y, ui.px(26.0), row).intersect(&view);
                    let pw = if offer { send.w - ui.px(4.0) } else { ui.measure(&took, small, Font::Text).min(line.w * 0.3) };
                    let title = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S32) - pw, ..line };
                    if writing {
                        self.unsent.insert(s.id.clone(), ui.inputs[self.name].text());
                        if self.searching || (ui.input.pressed && !ui.hovered(shown)) {
                            self.messaging = None;
                        } else if ui.key(NamedKey::Enter) && !ui.inputs[self.name].text().trim().is_empty() {
                            (self.relay, self.messaging) = (Some((s.id.clone(), ui.inputs[self.name].text())), None);
                            self.unsent.remove(&s.id);
                        }
                        let h = (size * LINE).round();
                        let field = Rect { w: line.w - ui.px(S24), ..title };
                        ui.fill(Rect::new(field.x - ui.px(8.0), r.y + ui.px(2.0), field.w + ui.px(S8), row - ui.px(S4)).intersect(&view), ui.px(ROUND), KEY);
                        ui.input_field(self.name, Rect::new(field.x, r.y + ((row - h) * 0.5).round(), field.w, h), size);
                        if ui.inputs[self.name].text().is_empty() {
                            let ghost = ui.fit(&format!("Message {to}"), size, Font::Text, field.w);
                            ui.text_in(&ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(field.intersect(&view)));
                        }
                        let node = ui.access.len();
                        ui.describe("subagent-message", Role::TextInput, format!("Message to {to}, the main agent passes it on. Enter sends it, Esc closes"), shown);
                        ui.access[node].value = Some(ui.spoken(self.name));
                        continue;
                    }
                    let fitted = ui.fit(name, size, Font::Text, title.w);
                    ui.text_in(&fitted, title, size, TEXT, Font::Text, Some(title.intersect(&view)));
                    if offer {
                        let tone = if ui.hovered(send) { TEXT } else { DIM };
                        let w = ui.measure(MESSAGE, small, Font::Icon);
                        ui.text_in(MESSAGE, Rect { x: (send.x + (send.w - w) * 0.5).round(), ..send }, small, tone, Font::Icon, Some(view));
                        ui.hint(send, "Message it: the main agent passes it on (Shift+Enter)");
                        ui.describe(format!("message:{}", s.id), Role::Button, format!("Message {to}"), send);
                        if ui.clicked(send) {
                            (self.messaging, self.searching, self.renaming) = (Some(s.id.clone()), false, None);
                            ui.set_input(self.name, self.unsent.get(&s.id).map_or("", String::as_str));
                        }
                    } else {
                        let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                        ui.text_in(&took, at, small, DIM, Font::Text, Some(at.intersect(&view)));
                    }
                    let about = [relay::clean(&s.kind, relay::KIND), model_label(&s.model), took].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    let write = writable.as_ref().map_or_else(|e| e.clone(), |()| "Shift+Enter or the send button writes to it".into());
                    if !on_back {
                        let tip = [state, about.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{tip}\n{write}"));
                    }
                    ui.describe(format!("subagent:{}", s.id), Role::Button, format!("Subagent {name}, {state}, {about}. {write}"), if offer { Rect { w: (send.x - shown.x).max(0.0), ..shown } } else { shown });
                    if picked && !(offer && ui.hovered(send)) {
                        opened = Some(s.id.clone());
                    }
                    continue;
                }
                Row::More(p, n) => {
                    let (subs, first) = (store.get(p).is_some(), !matches!(i.checked_sub(1).and_then(|k| items.get(k)), Some(Row::Sub(_))));
                    let said = ui.counted(&format!("sessions:more:{p}"), [n as f64], |[n]| if !subs { format!("Show {n} more") } else if first { format!("Show {}", plural(n as usize, "subagent")) } else { format!("+{n} more") });
                    ui.text_in(&said, Rect { x: line.x + ui.px(if subs { S24 * 2.0 } else { S24 }), ..line }, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("{}:{p}", if subs { "subagents-more" } else { "group-more" }), Role::Button, if subs { format!("Show {}", plural(n, "more subagent")) } else { format!("Show {}", plural(n, "more session")) }, shown);
                    if picked {
                        self.unfolded.push(p.to_string());
                    }
                    continue;
                }
                Row::Folder(s, n, shut) => {
                    let line = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24), ..line };
                    ui.text_in(if shut { CHEVRON_RIGHT } else { CHEVRON_DOWN }, line, small, DIM, Font::Icon, Some(view));
                    let (stored, hidden) = (s.shelf(), crate::privacy::on());
                    let name = match stored {
                        Some((root, "")) => group_name(config, root),
                        Some((root, sub)) if hidden => crate::config::folder_shown(&root.join(sub)).unwrap_or_default(),
                        _ => s.name.clone(),
                    };
                    let back = Rect { x: r.x + r.w - side, w: if hot && matches!(stored, Some((_, ""))) { side } else { 0.0 }, ..r }.intersect(&view);
                    let title = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24) - back.w, ..line };
                    let chats = ui.tally(&format!("sessions:folder:{}", s.key), n, "chat");
                    let said = ui.fit(&format!("{name} · {chats}"), small, Font::Text, title.w);
                    ui.text_in(&said, title, small, DIM, Font::Text, Some(title.intersect(&view)));
                    if !on_back {
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &match stored {
                            Some((root, sub)) => format!("{name}\n{}", crate::privacy::place(&if sub.is_empty() { root.to_path_buf() } else { root.join(sub) })),
                            None => format!("{name}\nChats the agents of this session ran in a folder of their own"),
                        });
                    }
                    let freeing = back.w > 0.0 && ui.hovered(back);
                    if back.w > 0.0 {
                        let w = ui.measure(UNARCHIVE, small, Font::Icon);
                        ui.text_in(UNARCHIVE, Rect { x: (back.x + (back.w - w) * 0.5).round(), ..back }, small, if freeing { TEXT } else { DIM }, Font::Icon, Some(view));
                        ui.hint(back, "Unarchive this folder and everything under it");
                    }
                    let node = ui.access.len();
                    ui.describe(format!("folder:{}", s.key), Role::Button, format!("{name}, {}. Click to {} them", if stored.is_some() { plural(n, "archived session") } else { format!("{} this session's agents started", plural(n, "chat")) }, if shut { "show" } else { "fold" }), shown);
                    ui.access[node].value = Some(if shut { "collapsed" } else { "expanded" }.into());
                    if back.w > 0.0 {
                        ui.describe(format!("unarchive:{}", s.key), Role::Button, format!("Unarchive {name}"), back);
                    }
                    if picked && freeing {
                        if let Some((root, _)) = stored {
                            shelve_folder(config, root);
                        }
                    } else if picked {
                        flip(&mut self.unfolded, &s.key);
                    }
                    continue;
                }
                Row::Label(said, busy) => {
                    let lead = if busy { ui.row_orb(line, Some(view)) } else { 0.0 };
                    ui.text_in(said, Rect { x: line.x + lead, ..line }, small, DIM, Font::Text, Some(view));
                    ui.describe("sessions-transcripts", Role::Label, said, shown);
                    continue;
                }
                Row::Group(f, n, shut) => {
                    let name = group_name(config, f);
                    let (real, put) = (!MADE_UP.map(Path::new).contains(&f) && !f.as_os_str().is_empty(), config.put_away(f));
                    if put {
                        ui.alpha *= 0.55;
                    }
                    let w = ui.measure(CHEVRON_RIGHT, small, Font::Icon);
                    ui.text_in(if shut { CHEVRON_RIGHT } else { CHEVRON_DOWN }, Rect { w, ..line }, small, DIM, Font::Icon, Some(view));
                    let count = ui.count_n(&format!("sessions:group:{}", f.display()), n).to_string();
                    let cw = ui.measure(&count, small, Font::Text);
                    let adds = docked && !MADE_UP.map(Path::new).contains(&f);
                    let add = Rect { x: r.x + r.w - side, w: if adds { side } else { 0.0 }, ..r };
                    let end = if adds { add.x - ui.px(4.0) } else { line.x + line.w };
                    let shelve = Rect { x: end - side, w: if hot && real { side } else { 0.0 }, ..r }.intersect(&view);
                    let title = Rect { x: line.x + ui.px(S24), w: end - line.x - ui.px(S32) - cw.max(shelve.w), ..line };
                    let fitted = ui.fit(&name, small, Font::Strong, title.w);
                    ui.text_in(&fitted, title, small, TEXT, Font::Strong, Some(title.intersect(&view)));
                    let shelving = shelve.w > 0.0 && ui.hovered(shelve);
                    if shelve.w > 0.0 {
                        let (icon, tip) = if put { (UNARCHIVE, "Unarchive this folder and everything under it") } else { (ARCHIVE, "Archive: hide this folder, everything under it and its strands. A new chat there brings it back") };
                        let w = ui.measure(icon, small, Font::Icon);
                        ui.text_in(icon, Rect { x: (shelve.x + (shelve.w - w) * 0.5).round(), ..shelve }, small, if shelving { TEXT } else { DIM }, Font::Icon, Some(view));
                        ui.hint(shelve, tip);
                    } else {
                        ui.text_in(&count, Rect { x: end - cw, w: cw, ..line }, small, DIM, Font::Text, Some(view));
                    }
                    let adding = adds && ui.hovered(add.intersect(&view));
                    let node = ui.access.len();
                    ui.describe(format!("group:{}", f.display()), Role::Button, format!("{name}, {}. Click to {} it", plural(n, "session"), if shut { "show" } else { "fold" }), shown);
                    ui.access[node].value = Some(if shut { "collapsed" } else { "expanded" }.into());
                    if shelve.w > 0.0 {
                        ui.describe(format!("group-archive:{}", f.display()), Role::Button, format!("{} {name}", if put { "Unarchive" } else { "Archive" }), shelve);
                    }
                    if adds {
                        let w = ui.measure("+", ui.px(17.0), Font::Text);
                        ui.text_in("+", Rect { x: (add.x + (add.w - w) * 0.5).round(), ..add }, ui.px(17.0), if adding { TEXT } else { DIM }, Font::Text, Some(view));
                        ui.hint(add.intersect(&view), &format!("New chat in {name}. Drag it onto the panes to place it"));
                        ui.describe(format!("group-new:{}", f.display()), Role::Button, format!("New chat in {name}"), add.intersect(&view));
                    }
                    if ![ACTIVE, ARCHIVED].map(Path::new).contains(&f) {
                        heads.push((f.to_path_buf(), shown));
                    }
                    if ui.input.secondary && hot {
                        let at = ui.input.cursor.unwrap_or(Vec2::new(shown.x, shown.y));
                        self.group_menu = Some((f.to_path_buf(), Rect::new(at.x, at.y, 1.0, 1.0), Menu::default()));
                    }
                    if picked && shelving {
                        shelve_folder(config, f);
                    } else if picked && adding {
                        (self.press, self.plus) = (ui.input.cursor.map(|c| (FRESH.to_string(), c)), Some(f.to_path_buf()));
                    } else if picked {
                        self.group_press = ui.input.cursor.map(|c| (f.to_path_buf(), c));
                    }
                    continue;
                }
                Row::Old(o) => {
                    mark(ui, Status::Done, line, view);
                    let name = if o.title.is_empty() { "Untitled session" } else { &*crate::privacy::chat(&o.id, &o.title) };
                    let age = ago(now.duration_since(o.when).unwrap_or_default().as_secs());
                    let pw = ui.measure(&age, small, Font::Text);
                    let title = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24 + S12) - pw, ..line };
                    let fitted = ui.fit(name, size, Font::Text, title.w);
                    ui.text_in(&fitted, title, size, TEXT, Font::Text, Some(title.intersect(&view)));
                    let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                    ui.text_in(&age, at, small, DIM, Font::Text, Some(at.intersect(&view)));
                    if !on_back {
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\nLast used {age} ago · {}", crate::privacy::place(&o.folder)));
                    }
                    ui.describe(format!("old:{}", o.id), Role::Button, format!("{name}, last used {age} ago. Click to open it"), shown);
                    if picked {
                        self.import = Some(o.clone());
                    }
                    continue;
                }
                Row::Found(h) => {
                    let name = &*crate::privacy::chat(&h.id, store.get(&h.id).map_or(h.title.as_str(), |a| a.title.as_str()));
                    let name = if name.is_empty() { "Untitled session" } else { name };
                    ui.text_in(MESSAGE, line, small, DIM, Font::Icon, Some(view));
                    let pw = ui.measure(name, small, Font::Text).min(line.w * 0.3);
                    let said = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24 + S12) - pw, ..line };
                    let fitted = ui.fit(&h.line, size, Font::Text, said.w);
                    ui.text_in(&fitted, said, size, TEXT, Font::Text, Some(said.intersect(&view)));
                    let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                    let fitted = ui.fit(name, small, Font::Text, pw);
                    ui.text_in(&fitted, at, small, DIM, Font::Text, Some(at.intersect(&view)));
                    if !on_back {
                        ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{}\n{}", h.line, crate::privacy::place(&h.folder)));
                    }
                    ui.describe(format!("transcript:{}", h.id), Role::Button, format!("{name}: {}", h.line), shown);
                    if picked {
                        self.find = Some((h.id.clone(), self.asked.clone()));
                    }
                    continue;
                }
            };
            if a.cloud.is_some() {
                ui.text_in(CLOUD, line, small, TEXT, Font::Icon, Some(view));
            } else {
                mark(ui, a.status, line, view);
            }
            let (starred, shelved) = (config.starred.contains(&a.id), config.archived.contains(&a.id));
            if shelved || olds.away.contains(&a.id) {
                ui.alpha *= 0.55;
            }
            let place = if starred { format!("{STAR} {}", folder(a)).trim_end().to_string() } else { folder(a) };
            let name = if a.title.is_empty() { "Untitled session" } else { &*crate::privacy::agent(a) };
            let editing = self.renaming.as_deref() == Some(a.id.as_str());
            let confirm = self.removing.as_ref().is_some_and(|(id, t, _)| *id == a.id && ui.time - t < CONFIRM_SECS);
            let keyed = self.removing.as_ref().is_some_and(|r| r.2);
            let tools = (hot || confirm || (self.searching && i == self.sel)) && !editing;
            let tool = ui.px(26.0);
            let erase = Rect::new(line.x + line.w - tool + ui.px(4.0), r.y, tool, row).intersect(&view);
            let edit = Rect { x: erase.x - tool, ..erase };
            let shelve = Rect { x: edit.x - tool, ..erase };
            let star = Rect { x: shelve.x - tool, ..erase };
            let place = if docked && group != Path::new(ACTIVE) { place.strip_suffix(folder(a).as_str()).unwrap_or(&place).trim_end().to_string() } else { place };
            let pw = if tools { tool * 4.0 - ui.px(12.0) } else if editing { 0.0 } else { ui.measure(&place, small, Font::Text).min(line.w * 0.4) };
            let title = Rect { x: line.x + ui.px(S24), w: line.w - ui.px(S24 + S12) - pw, ..line };
            if editing {
                if self.searching || (ui.input.pressed && !ui.hovered(shown)) {
                    self.renaming = None;
                } else if ui.key(NamedKey::Enter) {
                    self.did = Some(Did::Rename(a.id.clone(), ui.inputs[self.name].text())).filter(|_| !crate::privacy::on() || !ui.inputs[self.name].text().trim().is_empty());
                    self.renaming = None;
                }
                let h = (size * LINE).round();
                ui.input_field(self.name, Rect::new(title.x, r.y + ((row - h) * 0.5).round(), title.w, h), size);
                if crate::privacy::on() && ui.inputs[self.name].text().is_empty() {
                    ui.text_in(name, Rect { x: title.x + ui.caret_room(), ..title }, size, DIM, Font::Text, Some(title.intersect(&view)));
                }
                let node = ui.access.len();
                ui.describe("session-name", Role::TextInput, format!("New name for {name}, Enter saves it, Esc cancels"), shown);
                ui.access[node].value = Some(ui.spoken(self.name));
                continue;
            }
            if confirm {
                let fitted = ui.fit(if keyed { "Press Delete again" } else { "Click the bin again to delete" }, size, Font::Text, title.w);
                ui.text_in(&fitted, title, size, RED, Font::Text, Some(title.intersect(&view)));
            } else {
                let fitted = ui.fit(name, size, Font::Text, title.w);
                ui.text_in(&fitted, title, size, TEXT, Font::Text, Some(title.intersect(&view)));
            }
            if !on_back {
                let (model, folder) = (model_label(&a.model), if place.is_empty() { "No folder".into() } else { crate::privacy::place(&a.folder) });
                let state = if let Some(c) = &a.cloud { format!("Cloud session {}", crate::agents::cloud::place(c)) } else { status_word(a.status) };
                let about = [state, model, folder].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                ui.hint_beside(Rect { x: rect.x, w: rect.w, ..shown }, &format!("{name}\n{about}"));
            }
            if tools {
                let tools = [
                    (star, if starred { STAR } else { UNSTAR }, Font::Text, if starred { "Unstar" } else { "Star: keep it at the top" }, "star", if starred { "Unstar" } else { "Star" }),
                    (shelve, if shelved { UNARCHIVE } else { ARCHIVE }, Font::Icon, if shelved { "Unarchive" } else { "Archive: hide it from the list and the scene" }, "archive", if shelved { "Unarchive" } else { "Archive" }),
                    (edit, RENAME, Font::Icon, "Rename (F2)", "rename", "Rename"),
                    (erase, DELETE, Font::Icon, "Delete: the transcript goes to the Recycle Bin (Delete)", "delete", "Delete"),
                ];
                for (at, icon, font, tip, key, verb) in tools {
                    let tone = if confirm && key == "delete" { RED } else if ui.hovered(at) || (key == "star" && starred) { TEXT } else { DIM };
                    let w = ui.measure(icon, small, font);
                    ui.text_in(icon, Rect { x: (at.x + (at.w - w) * 0.5).round(), ..at }, small, tone, font, Some(view));
                    ui.hint(at, tip);
                    ui.describe(format!("{key}:{}", a.id), Role::Button, format!("{verb} {name}"), at);
                }
                if ui.clicked(star) {
                    flip(&mut config.starred, &a.id);
                    config.save();
                } else if ui.clicked(shelve) {
                    flip(&mut config.archived, &a.id);
                    config.save();
                    self.did = Some(Did::Hidden);
                } else if ui.clicked(edit) {
                    (self.renaming, self.searching, self.removing) = (Some(a.id.clone()), false, None);
                    ui.set_input(self.name, if crate::privacy::on() { "" } else { &a.title });
                } else if ui.clicked(erase) && confirm {
                    (self.did, self.removing) = (Some(Did::Delete(vec![a.id.clone()])), None);
                } else if ui.clicked(erase) {
                    self.removing = Some((a.id.clone(), ui.time, false));
                }
            } else {
                let at = Rect { x: line.x + line.w - pw, w: pw, ..line };
                let place = ui.fit(&place, small, Font::Text, at.w);
                ui.text_in(&place, at, small, DIM, Font::Text, Some(at.intersect(&view)));
            }
            if ui.input.secondary && hot {
                let at = ui.input.cursor.unwrap_or(Vec2::new(shown.x, shown.y));
                self.menu = Some((a.id.clone(), Rect::new(at.x, at.y, 1.0, 1.0)));
            }
            let on_tool = tools && [star, shelve, edit, erase].iter().any(|t| ui.hovered(*t));
            let state = if a.cloud.is_some() { "Cloud session".into() } else { status_word(a.status) };
            let marks = [(starred, ", starred"), (shelved, ", archived"), (chosen, ", selected")].iter().filter(|m| m.0).map(|m| m.1).collect::<String>();
            ui.describe(format!("session:{}", a.id), Role::Button, format!("{name}, {state}, {}{marks}. F2 renames, Delete deletes, Ctrl or Shift click selects", folder(a)), if tools { Rect { w: (star.x - shown.x).max(0.0), ..shown } } else { shown });
            if picked && !on_tool && (ctrl || shift) {
                pick(&mut self.picked, &mut self.anchor, &order, &a.id, ctrl, shift);
                self.bulk = None;
            } else if picked && !on_tool && docked {
                self.press = ui.input.cursor.map(|c| (a.id.clone(), c));
            } else if picked && !on_tool {
                (self.picked, self.bulk, self.anchor) = (Vec::new(), None, Some(a.id.clone()));
                opened = Some(a.id.clone());
            }
        }
        if let Some((id, from)) = self.press.clone() {
            let far = cursor.is_some_and(|c| c.distance(from) > ui.px(8.0));
            if far && ui.input.down && self.drag.is_none() {
                self.drag = Some(id.clone());
            }
            if !ui.input.down && !ui.input.pressed {
                self.press = None;
                match self.drag.take() {
                    Some(id) => self.dropped = Some(id),
                    None if id == FRESH => self.fresh = self.plus.take(),
                    None => {
                        (self.picked, self.bulk, self.anchor) = (Vec::new(), None, Some(id.clone()));
                        opened = Some(id);
                    }
                }
            }
        }
        let folders: Vec<&Path> = items.iter().filter_map(|r| if let Row::Group(f, ..) = r { Some(*f).filter(|f| !MADE_UP.map(Path::new).contains(f)) } else { None }).collect();
        if let Some((f, from)) = self.group_press.clone() {
            if ui.input.down && ![ACTIVE, ARCHIVED].map(Path::new).contains(&f.as_path()) && cursor.is_some_and(|c| c.distance(from) > ui.px(8.0)) {
                self.group_drag = Some(f.clone());
            }
            let onto = cursor.and_then(|c| heads.iter().find(|h| h.1.contains(c) && (c.y - h.1.y - h.1.h * 0.5).abs() < h.1.h * INTO)).filter(|h| movable(&f) && movable(&h.0) && h.0 != f).cloned();
            let slot = cursor.map(|c| heads.iter().position(|h| c.y < h.1.y + h.1.h * 0.5).unwrap_or(heads.len()));
            let before = |t: usize| heads.get(t).map(|h| h.0.as_path()).or_else(|| heads.last().and_then(|l| folders.iter().skip_while(|g| **g != l.0).nth(1).copied()));
            if let (Some(_), Some((_, at))) = (&self.group_drag, &onto) {
                ui.fill(*at, ui.px(ROUND), super::veil(super::DROP, 0.16));
            } else if let (Some(_), Some(t)) = (&self.group_drag, slot) {
                let y = heads.get(t).map_or_else(|| heads.last().map_or(view.y, |l| l.1.y + l.1.h), |h| h.1.y);
                ui.fill(Rect::new(view.x + ui.px(8.0), y - ui.px(1.0), view.w - ui.px(16.0), ui.px(2.0)), ui.px(1.0), super::DROP);
            }
            if !ui.input.down && !ui.input.pressed {
                self.group_press = None;
                match (self.group_drag.take(), slot) {
                    (Some(f), _) if onto.is_some() => {
                        let (to, _) = onto.expect("checked just above");
                        config.merge_folder(&f, &to);
                        config.save();
                    }
                    (Some(f), Some(t)) => {
                        config.folder_order = reorder(&folders, &f, before(t));
                        config.save();
                    }
                    (Some(_), None) => {}
                    (None, _) => self.flip_group(&f),
                }
            }
        }
        if let Some((f, anchor, mut menu)) = self.group_menu.take() {
            let real = !MADE_UP.map(Path::new).contains(&f.as_path());
            let at = folders.iter().position(|g| *g == f);
            let shut = nest::closed(&self.collapsed, &f);
            let mut items: Vec<(&str, u8)> = Vec::new();
            if real {
                items.extend([("New chat here", 0), ("Open the folder", 1), ("Copy its path", 2)]);
            }
            items.push((if shut { "Show its sessions" } else { "Fold it" }, 3));
            if at.is_some_and(|i| i > 0) {
                items.extend([("Move to top", 7), ("Move up", 4)]);
            }
            if at.is_some_and(|i| i + 1 < folders.len()) {
                items.extend([("Move down", 5), ("Move to bottom", 8)]);
            }
            if real && !f.as_os_str().is_empty() {
                items.push((if config.put_away(&f) { "Unarchive" } else { "Archive" }, 6));
            }
            let guests: Vec<PathBuf> = config.merged_folders.iter().filter(|m| m.1 == f).map(|m| m.0.clone()).collect();
            let mut labels: Vec<String> = items.iter().map(|i| i.0.to_string()).collect();
            labels.extend(guests.iter().map(|g| format!("Take out {}", group_name(config, g))));
            match ui.menu(&mut menu, anchor, false, ui.px(170.0), &labels) {
                Some(i) if i >= items.len() => {
                    menu.closing = true;
                    config.merged_folders.retain(|m| m.0 != guests[i - items.len()]);
                    config.save();
                }
                Some(i) => {
                    menu.closing = true;
                    match (items[i].1, at) {
                        (0, _) => self.fresh = Some(f.clone()),
                        (1, _) if !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed) => _ = crate::platform::open(&f),
                        (2, _) => Ui::copy(f.display().to_string()),
                        (3, _) => self.flip_group(&f),
                        (6, _) => shelve_folder(config, &f),
                        (4, Some(k)) => config.folder_order = reorder(&folders, &f, Some(folders[k - 1])),
                        (5, Some(k)) => config.folder_order = reorder(&folders, &f, folders.get(k + 2).copied()),
                        (7, _) => config.folder_order = reorder(&folders, &f, folders.first().copied()),
                        (8, _) => config.folder_order = reorder(&folders, &f, None),
                        _ => {}
                    }
                    if matches!(items[i].1, 4 | 5 | 7 | 8) {
                        config.save();
                    }
                }
                None if !menu.closing && (ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.input.cursor.is_some_and(|c| menu.rect.contains(c)))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                self.group_menu = Some((f, anchor, menu));
            }
        }
        ui.alpha = row_alpha;
        if !self.picked.is_empty() {
            self.bulk_bar(ui, Rect::new(inner.x, view.y + view.h + ui.px(S4), inner.w, tall));
        }
        ui.scroll_cue(self.scroll.pos, self.scroll.content, view);
        back.draw(ui, &mut self.scroll);
        ui.alpha = alpha;
        ui.input.cursor = cursor;
        if opened.is_some() || self.find.is_some() || self.import.is_some() {
            self.searching = false;
        }
        if let Some(Did::Delete(ids)) = &self.did {
            Arc::make_mut(&mut self.olds).retain(|o| !ids.contains(&o.id));
        }
        if self.searching() {
            ui.scope(first, false);
        }
        opened
    }

    fn confirm_bulk(&mut self, time: f32, keyed: bool) {
        if self.bulk.is_some_and(|(t, _)| time - t < CONFIRM_SECS) {
            (self.did, self.bulk) = (Some(Did::Delete(std::mem::take(&mut self.picked))), None);
        } else {
            self.bulk = Some((time, keyed));
        }
    }

    fn bulk_bar(&mut self, ui: &mut Ui, at: Rect) {
        let (size, small, n) = (ui.px(14.0), ui.px(12.0), self.picked.len());
        let confirm = self.bulk.filter(|(t, _)| ui.time - t < CONFIRM_SECS);
        let (label, room) = ui.counted_in("sessions:delete", [n as f64], |[n]| format!("Delete {n}"));
        let dw = ui.measure(&room, small, Font::Text) + ui.px(16.0);
        let clear = Rect::new(at.x + at.w - at.h, at.y, at.h, at.h);
        let delete = Rect::new(clear.x - ui.px(4.0) - dw, at.y + ui.px(S4), dw, at.h - ui.px(S8));
        let said = match confirm {
            Some((_, true)) => "Press again".to_string(),
            Some(_) => "Click again".to_string(),
            None => ui.counted("sessions:selected", [n as f64], |[n]| format!("{n} selected")),
        };
        let left = Rect { w: delete.x - at.x - ui.px(4.0), ..at };
        let fitted = ui.fit(&said, size, Font::Text, left.w);
        ui.text_in(&fitted, left, size, if confirm.is_some() { RED } else { DIM }, Font::Text, Some(left));
        ui.fill(delete, ui.px(ROUND), KEY);
        if ui.button(delete) {
            self.confirm_bulk(ui.time, false);
        }
        ui.text_in(&label, Rect { x: delete.x + ui.px(8.0), ..delete }, small, if confirm.is_some() { RED } else { TEXT }, Font::Text, Some(delete));
        ui.hint(delete, "Delete the selected sessions: their transcripts go to the Recycle Bin (Delete)");
        ui.describe("sessions-delete-picked", Role::Button, format!("Delete {}, the transcripts go to the Recycle Bin", plural(n, "selected session")), delete);
        if ui.button(clear) {
            (self.picked, self.bulk) = (Vec::new(), None);
        }
        let w = ui.measure(CROSS, small, Font::Icon);
        ui.text_in(CROSS, Rect { x: (clear.x + (clear.w - w) * 0.5).round(), ..clear }, small, DIM, Font::Icon, Some(at));
        ui.hint(clear, "Clear the selection (Esc)");
        ui.describe("sessions-unpick", Role::Button, "Clear the selection", clear);
    }
}

fn reorder(folders: &[&Path], moved: &Path, before: Option<&Path>) -> Vec<PathBuf> {
    let before = if before == Some(moved) { folders.iter().skip_while(|f| **f != moved).nth(1).copied() } else { before };
    let mut out: Vec<PathBuf> = folders.iter().filter(|f| **f != moved).map(|f| f.to_path_buf()).collect();
    let at = before.and_then(|b| out.iter().position(|f| f == b)).unwrap_or(out.len());
    out.insert(at, moved.to_path_buf());
    out
}

fn movable(f: &Path) -> bool {
    !f.as_os_str().is_empty() && !MADE_UP.map(Path::new).contains(&f)
}

fn shelve_folder(config: &mut Config, folder: &Path) {
    if !config.bring_back(folder) {
        config.archive_folder(folder);
    }
    config.save();
}

/// The round button in the bottom right of a scrolled list that takes it back to the top; the list leaves `ui.px(36.0)` free below its end for it.
pub(super) struct BackToTop {
    key: &'static str,
    rect: Rect,
    lifted: f32,
}

impl BackToTop {
    pub(super) fn new(ui: &mut Ui, scroll: &Scroll, view: Rect, key: &'static str) -> Self {
        let side = ui.px(28.0);
        let lifted = ui.transition(key, scroll.pos > 1.0 && view.h > side + ui.px(12.0), super::anim::FAST);
        BackToTop { key, rect: Rect::new(view.x + view.w - side - ui.px(S8), view.y + view.h - side - ui.px(S8), side, side), lifted }
    }

    pub(super) fn hovered(&self, ui: &Ui) -> bool {
        self.lifted > 0.0 && ui.hovered(self.rect)
    }

    pub(super) fn draw(self, ui: &mut Ui, scroll: &mut Scroll) {
        if self.lifted <= 0.0 {
            return;
        }
        let (back, on, small) = (self.rect, self.hovered(ui), ui.px(12.0));
        let faded = ui.alpha;
        ui.alpha *= self.lifted;
        ui.occlude(back);
        ui.popup(back, back.w * 0.5, 1.0);
        if on {
            ui.fill(back, back.w * 0.5, HOVER);
        }
        let iw = ui.measure(TOP, small, Font::Icon);
        ui.text_in(TOP, Rect { x: back.x + ((back.w - iw) * 0.5).round(), ..back }, small, if on { TEXT } else { DIM }, Font::Icon, Some(back));
        ui.hint(back, "Back to top");
        ui.describe(self.key, Role::Button, "Back to top", back);
        if on && ui.input.pressed {
            scroll.target = 0.0;
        }
        ui.alpha = faded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentEvent;
    use crate::ui::Key;

    #[test]
    fn a_saved_layout_comes_back_and_still_fits_the_window() {
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        (s.offset, s.size, s.folded, s.pinned, s.open) = (Vec2::new(5000.0, 4000.0), Vec2::new(9000.0, 9000.0), false, true, true);
        (s.collapsed, s.unfolded) = (vec!["/w/api".into()], vec!["a".into()]);
        let saved = json!({"sessions": s.layout().unwrap()});
        let mut back = Sessions::new(&mut ui).restored(saved);
        assert!(back.open && back.pinned && back.size.x == 9000.0);
        assert_eq!((back.collapsed.as_slice(), back.unfolded.as_slice()), (&[PathBuf::from("/w/api")][..], &["a".to_string()][..]), "groups stay as they were left");
        back.unfolded.push("/w/api".into());
        back.flip_group(Path::new("/w/api"));
        assert!(back.collapsed.is_empty() && back.unfolded == ["a"], "a folder that opens again shows its first rows");
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
        back.build(&mut ui, &Store::default(), &[], &mut Config::default(), &[]);
        let r = back.rect.unwrap();
        assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1280.0 && r.y + r.h <= 800.0, "{r:?}");
        let bad = Sessions::new(&mut ui).restored(json!({"sessions": {"offset": "x", "size": [1], "pinned": 3}}));
        assert!(bad.offset == Vec2::ZERO && bad.size == Vec2::ZERO && !bad.pinned && !bad.open);
        [("a", "eco"), ("b", "none"), ("a", "feather")].iter().for_each(|(id, m)| back.keep_mode(id, m));
        let kept = Sessions::new(&mut ui).restored(back.cards.clone()).modes();
        assert_eq!((kept.len(), kept["a"].as_str(), kept["b"].as_str()), (2, "feather", "none"), "each chat's last mode comes back after a restart");
        [("a", "ui", ""), ("b", "bugs", "bugs"), ("a", "ui", "ui"), ("b", "", "")].iter().for_each(|(id, r, t)| back.keep_role(id, r, t));
        assert_eq!(Sessions::new(&mut ui).restored(back.cards.clone()).roles(), [("a".to_string(), ("ui".to_string(), "ui".to_string()))].into(), "each chat's specialization comes back after a restart");
        back.keep_chat_size("a", Vec2::new(40.0, -20.0));
        back.keep_chat_size("a", Vec2::new(80.0, 10.0));
        assert_eq!((back.chat_size("a"), back.chat_size("b")), (Vec2::new(80.0, 10.0), Vec2::ZERO));
        assert_eq!(back.cards["chats"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn the_list_filters_and_sorts_root_sessions() {
        let mut store = Store::default();
        for (id, folder, title) in [("a", "C:\\work\\nova", "Fix the bar"), ("b", "C:\\work\\tickr", "Add alerts"), ("c", "C:\\work\\nova", "Write docs")] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: folder.into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(title.into()));
        }
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
        store.apply("b", AgentEvent::Status(Status::NeedsPermission));
        store.apply("c", AgentEvent::Status(Status::Done));
        let ids = |q: &str, sort: usize| listed(&store, q, sort, SystemTime::now() + Duration::from_secs(5)).iter().map(|a| a.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("", 2), ["b", "a", "c"], "by name, without the subagent");
        assert_eq!(ids("", 1)[0], "b", "a permission request comes first");
        assert_eq!(ids("NOVA", 0).len(), 2, "search matches the folder, any case");
        assert_eq!(ids("opus", 0).len(), 3, "and the model");
        assert_eq!(ids("", 3), ["b", "a", "c"], "by folder, with the permission request still first");
        assert_eq!(ids("", 0).last(), Some(&"c"), "live sessions come before ended ones");
        assert_eq!(ids("", 0)[0], "b", "a permission request comes first under Recent too");
        store.apply("c", AgentEvent::Status(Status::Error));
        for sort in 0..SORTS.len() {
            let top: Vec<_> = listed(&store, "", sort, SystemTime::now()).into_iter().take(2).map(|a| a.id.as_str()).collect();
            assert!(top.contains(&"b") && top.contains(&"c"), "permission and error rows lead under {}", SORTS[sort]);
        }
    }

    fn family() -> Store {
        let mut store = Store::default();
        for (id, title) in [("a", "Fix the bar"), ("b", "Add alerts")] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(title.into()));
        }
        for (n, status) in [Status::Done, Status::Working, Status::Error, Status::Done, Status::Working, Status::Done].into_iter().enumerate() {
            let id = format!("s{n}");
            store.apply("a", AgentEvent::Subagent { id: id.clone(), title: format!("helper {n}"), model: None });
            store.apply(&id, AgentEvent::Kind(if n == 2 { "Explore" } else { "general-purpose" }.into()));
            if status != Status::Working {
                store.apply(&id, AgentEvent::TurnEnd { duration_ms: 1000, windows: Vec::new(), error: status == Status::Error });
            }
        }
        store
    }

    fn shape(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| match r { Row::Session(a) => a.id.clone(), Row::Sub(s) => format!("  {}:{}", s.id, s.status.label()), Row::More(p, n) => format!("  {p}+{n}"), Row::Label(said, _) => said.to_string(), Row::Found(h) => format!("~{}", h.id), Row::Old(o) => format!("old:{}", o.id), Row::Folder(s, n, shut) => format!("  ({}) {n}{}", s.name, if *shut { " shut" } else { "" }), Row::Group(f, n, shut) => format!("[{}] {n}{}", f.display(), if *shut { " shut" } else { "" }) }).collect()
    }

    #[test]
    fn subagents_sit_under_their_session_running_first_and_fold_past_a_handful() {
        let store = family();
        let list = |q: &str| listed(&store, q, 2, SystemTime::now());
        assert_eq!(shape(&rows(&subs(&store), &list(""), "", &[], false)), ["b", "a", "  s4:working", "  s1:working", "  s5:done", "  a+3"], "newest first within each state");
        let all = shape(&rows(&subs(&store), &list(""), "", &["a".into()], false));
        assert_eq!(all[2..].to_vec(), ["  s4:working", "  s1:working", "  s5:done", "  s3:done", "  s2:error", "  s0:done"], "unfolded, every subagent shows");
        assert_eq!(list("").len(), 2, "the header still counts sessions");
        assert_eq!(shape(&rows(&subs(&store), &list(""), "", &[], true)), ["b", "a", "  a+6"], "docked, subagents stay folded under their chat");
        assert_eq!(shape(&rows(&subs(&store), &list(""), "", &["a".into()], true)).len(), 8, "until the row is opened");
    }

    #[test]
    fn a_docked_group_lists_its_newest_chats_and_offers_the_rest() {
        let nova = "work/nova";
        let store = folders(&[("a", nova), ("b", nova), ("c", nova)]);
        let list = listed(&store, "", 2, SystemTime::now());
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "", &[], &HashSet::default(), Some(2), &[])), [format!("[{nova}] 3"), "a".into(), "b".into(), format!("  {nova}+1")]);
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "", &[nova.into()], &HashSet::default(), Some(2), &[])).len(), 4, "Show more lists the whole group");
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "c", &[], &HashSet::default(), Some(2), &[])).len(), 4, "a search is never cut short");
    }

    fn grouped_olds(olds: Vec<Old>) -> Vec<(PathBuf, Vec<Old>)> {
        nest::nest(&Store::default(), &olds, &Config::default(), &HashMap::default(), &[]).groups
    }

    fn old(id: &str, folder: &str) -> Old {
        Old { id: id.into(), provider: "claude", title: id.to_uppercase(), folder: folder.into(), home: crate::config::home_of(Path::new(folder)), by: None, hand: true, model: String::new(), when: SystemTime::now(), path: PathBuf::new() }
    }

    #[test]
    fn a_docked_group_lists_the_sessions_that_left_the_store_after_its_chats_and_temporary_folders_share_one_group() {
        let (nova, halo) = ("work/nova", "work/halo");
        let store = folders(&[("a", nova)]);
        let list = listed(&store, "", 2, SystemTime::now());
        let all = grouped_olds(vec![old("x", nova), old("t", "/tmp/probe"), old("y", halo), old("z", nova), old("u", "/tmp/other")]);
        assert_eq!(all.iter().map(|g| (g.0.to_str().unwrap(), g.1.len())).collect::<Vec<_>>(), [(nova, 2), (halo, 1), (TEMP, 2)]);
        let rest: Vec<(&Path, Vec<&Old>)> = all.iter().map(|g| (g.0.as_path(), g.1.iter().collect())).collect();
        let want = [format!("[{nova}] 3"), "a".into(), "old:x".into(), format!("  {nova}+1"), format!("[{halo}] 1"), "old:y".into(), format!("[{TEMP}] 2"), "old:t".into(), "old:u".into()];
        assert_eq!(shape(&grouped(&subs(&store), &list, &rest, &Tree::default(), "", &[], &HashSet::default(), Some(2), &[])), want);
    }

    #[test]
    fn a_later_scan_leaves_the_list_alone_until_it_ends_with_something_new() {
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        let mut scan = |s: &mut Sessions, all: Vec<Old>, done: bool| {
            s.scan = Some(Arc::new(std::sync::Mutex::new((Some(all), done))));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            s.build(&mut ui, &Store::default(), &[], &mut Config::default(), &[]);
            s.olds.clone()
        };
        assert_eq!(scan(&mut s, vec![old("x", "/work/api")], false).len(), 1, "the first scan shows what it has so far");
        let full = vec![old("x", "/work/api"), old("y", "/work/web")];
        let first = scan(&mut s, full.clone(), true);
        assert!(s.loaded && first.len() == 2);
        assert!(Arc::ptr_eq(&scan(&mut s, vec![old("x", "/work/api")], false), &first), "a later scan that is still reading changes nothing");
        assert!(Arc::ptr_eq(&scan(&mut s, full, true), &first), "nor does one that found the same sessions");
        assert_eq!(scan(&mut s, vec![old("x", "/work/api")], true).len(), 1);
    }

    #[test]
    fn a_docked_old_session_shows_until_the_store_has_it_and_a_click_asks_to_open_it() {
        let store = folders(&[("a", "work/nova")]);
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        (s.dock, s.olds) = (Some(Rect::new(12.0, 40.0, 300.0, 700.0)), Arc::new(vec![old("a", "work/nova"), old("x", "work/nova")]));
        let mut config = Config::default();
        config.layout = "console".into();
        let mut frame = |s: &mut Sessions, at: Option<&str>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed) = (centre.or(Some(Vec2::ZERO)), centre.is_some());
            s.build(&mut ui, &store, &[], &mut config, &[]);
            ui.access.iter().map(|a| (a.key.clone(), a.label.clone())).collect::<Vec<_>>()
        };
        let rows = frame(&mut s, None);
        let has = |key: &str| rows.iter().any(|r| r.0 == key);
        assert!(has("old:x") && !has("old:a") && has("session:a"), "{rows:?}");
        assert!(rows.iter().any(|r| r.0 == "group:work/nova" && r.1.starts_with("nova, 2 sessions")), "the folder counts both: {rows:?}");
        frame(&mut s, Some("old:x"));
        assert_eq!(s.import.take().map(|o| o.id).as_deref(), Some("x"));
        s.did = Some(Did::Delete(vec!["x".into()]));
        frame(&mut s, None);
        assert!(!frame(&mut s, None).iter().any(|r| r.0 == "old:x"), "a deleted session does not come back as an old row");
    }

    #[test]
    fn the_folders_of_a_sessions_agents_fold_under_it() {
        let store = folders(&[("a", "work/nova")]);
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let made = |id: &str, folder: &str, by: Option<&str>| Old { by: by.map(String::from), hand: false, ..old(id, folder) };
        s.dock = Some(Rect::new(12.0, 40.0, 300.0, 700.0));
        s.olds = Arc::new(vec![made("x", "pub/1/work", Some("a")), made("y", "pub/2/work", Some("a")), made("z", "pub/3/work", None)]);
        let mut config = Config::default();
        config.layout = "console".into();
        let mut frame = |s: &mut Sessions, at: Option<&str>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed) = (centre.or(Some(Vec2::ZERO)), centre.is_some());
            s.build(&mut ui, &store, &[], &mut config, &[]);
            ui.access.iter().filter(|a| ["session:", "old:", "folder:", "group:"].iter().any(|k| a.key.starts_with(k))).map(|a| (a.key.clone(), a.rect.x)).collect::<Vec<_>>()
        };
        let keys = |rows: &[(String, f32)]| rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>();
        let shut = frame(&mut s, None);
        let temp = format!("group:{TEMP}");
        assert_eq!(keys(&shut), ["group:work/nova", "session:a", "folder:a/work", temp.as_str(), "old:z"]);
        frame(&mut s, Some("folder:a/work"));
        frame(&mut s, None);
        assert_eq!(keys(&frame(&mut s, None)), ["group:work/nova", "session:a", "folder:a/work", "old:x", "old:y", temp.as_str(), "old:z"]);
        frame(&mut s, Some("folder:a/work"));
        assert_eq!(keys(&frame(&mut s, None)), keys(&shut), "a second click folds it again");
    }

    #[test]
    fn a_search_keeps_a_session_with_its_subagents_and_a_matching_subagent_with_its_session() {
        let store = family();
        let found = |q: &str| shape(&rows(&subs(&store), &listed(&store, q, 2, SystemTime::now()), q, &[], false));
        assert_eq!(found("helper 2"), ["a", "  s2:error"], "a subagent match brings its session and only that subagent");
        assert_eq!(found("explore"), ["a", "  s2:error"], "the agent type is searched too");
        assert_eq!(found("fix the"), ["a", "  s4:working", "  s1:working", "  s5:done", "  a+3"], "a session match keeps its subagents");
        assert_eq!(found("alerts"), ["b"]);
    }

    #[test]
    fn clicking_or_entering_a_subagent_row_opens_that_subagent_and_more_unfolds() {
        let store = family();
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, at: Option<&str>, keys: Vec<Key>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(Some(Vec2::ZERO)), centre.is_some(), keys);
            let opened = s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        let (_, keys) = frame(&mut s, None, Vec::new());
        assert!(keys.contains(&"subagent:s4".to_string()) && !keys.contains(&"subagent:s0".to_string()), "{keys:?}");
        assert_eq!(frame(&mut s, Some("subagent:s4"), Vec::new()).0.as_deref(), Some("s4"));
        frame(&mut s, Some("subagents-more:a"), Vec::new());
        let (_, keys) = frame(&mut s, None, Vec::new());
        assert!(keys.contains(&"subagent:s0".to_string()), "+3 more unfolds the rest");
        s.searching = true;
        let down = || vec![Key::Named(NamedKey::ArrowDown)];
        frame(&mut s, None, down());
        frame(&mut s, None, down());
        assert_eq!(frame(&mut s, None, vec![Key::Named(NamedKey::Enter)]).0.as_deref(), Some("s4"), "Enter on the row under its session opens it too");
    }

    #[test]
    fn a_subagent_row_opens_a_message_box_that_sends_on_enter_and_shift_enter_opens_it_from_the_keyboard() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work\\nova".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Subagent { id: "s0".into(), title: "helper".into(), model: None });
        store.apply("s0", AgentEvent::AgentId("a0".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, at: Option<&str>, pressed: bool, mut keys: Vec<Key>| {
            let shift = keys.first() == Some(&Key::Shortcut("Shift".into()));
            keys.retain(|k| *k != Key::Shortcut("Shift".into()));
            ui.input.mods = if shift { winit::keyboard::ModifiersState::SHIFT } else { winit::keyboard::ModifiersState::empty() };
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(ui.input.cursor), pressed, keys);
            let opened = s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        frame(&mut s, None, false, Vec::new());
        let (_, keys) = frame(&mut s, Some("subagent:s0"), false, Vec::new());
        assert!(keys.contains(&"message:s0".to_string()), "a hovered subagent row offers the send button: {keys:?}");
        assert_eq!(frame(&mut s, Some("message:s0"), true, Vec::new()).0, None, "the button does not open the subagent");
        let (_, keys) = frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert!(keys.contains(&"subagent-message".to_string()) && s.relay.is_none() && s.searching(), "empty text sends nothing and the box stays");
        frame(&mut s, None, false, vec![Key::Text("use the fast path".into())]);
        frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.relay.take(), Some(("s0".into(), "use the fast path".into())));
        let (_, keys) = frame(&mut s, None, false, Vec::new());
        assert!(!keys.contains(&"subagent-message".to_string()), "sent, the box closes");
        s.searching = true;
        frame(&mut s, None, false, vec![Key::Named(NamedKey::ArrowDown)]);
        let (opened, _) = frame(&mut s, None, false, vec![Key::Shortcut("Shift".into()), Key::Named(NamedKey::Enter)]);
        let (_, keys) = frame(&mut s, None, false, Vec::new());
        assert!(opened.is_none() && keys.contains(&"subagent-message".to_string()), "Shift+Enter on the row opens its box");
        drop(frame);
        s.escape(&mut ui);
        assert!(!s.searching() && s.open, "Esc closes the box and keeps the list");
    }

    #[test]
    fn a_search_also_lists_sessions_whose_text_matches_and_enter_picks_one_to_find_in() {
        let mut store = family();
        store.apply("b", AgentEvent::Text(crate::agents::Message { user: false, text: "Done.\nThe bucket refills each second".into(), ..Default::default() }));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.keys) = (Some(Vec2::ZERO), keys);
            s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            ui.access.iter().filter(|a| a.key.starts_with("transcript:")).map(|a| a.label.clone()).collect::<Vec<_>>()
        };
        frame(&mut s, vec![Key::Text("REFILLS".into())]);
        assert_eq!(frame(&mut s, Vec::new()), ["Add alerts: The bucket refills each second"], "the matching line, under the session's title");
        frame(&mut s, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut s, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.find, Some(("b".into(), "refills".into())), "the heading is skipped and Enter hands the query on");
    }

    #[test]
    fn the_picked_row_stays_picked_when_the_list_re_sorts() {
        let mut store = Store::default();
        for id in ["s0", "s1", "s2"] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "work".into(), model: String::new(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(id.into()));
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, store: &Store, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.keys) = (Some(Vec2::ZERO), keys);
            s.build(&mut ui, store, &[], &mut Config::default(), &[]);
            s.held.clone()
        };
        frame(&mut s, &store, Vec::new());
        let picked = frame(&mut s, &store, vec![Key::Named(NamedKey::ArrowDown)]).unwrap();
        let other = ["s0", "s1", "s2"].into_iter().find(|id| picked != format!("chat:{id}")).unwrap();
        let at = s.sel;
        store.apply(other, AgentEvent::Status(Status::NeedsPermission));
        store.agents.reverse();
        for _ in 0..3 {
            assert_eq!(frame(&mut s, &store, Vec::new()), Some(picked.clone()), "row {at} moved to {}", s.sel);
        }
    }

    #[test]
    fn row_tooltips_stay_warm_between_sessions_and_a_pinned_list_survives_a_dismissal() {
        let mut store = Store::default();
        for id in ["s0", "s1"] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed) = (Some(cursor), pressed);
            s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            let centre = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap();
            let found = [centre("session:s0"), centre("session:s1"), centre("sessions-pin")];
            let before = ui.quads.len();
            ui.hints();
            (found, ui.quads.len() > before)
        };
        let ([first, second, pin], _) = frame(&mut s, Vec2::ZERO, false);
        assert!(!frame(&mut s, first, false).1, "a row's tooltip waits for the pointer to rest");
        assert!((0..6).map(|_| frame(&mut s, first, false).1).last().unwrap());
        assert!(frame(&mut s, second, false).1, "the next row's tooltip shows at once");
        s.dismiss();
        assert!(!s.open, "a click elsewhere closes the list");
        s.open = true;
        frame(&mut s, pin, true);
        s.dismiss();
        assert!(s.pinned && s.open, "unless it is pinned");
    }

    #[test]
    fn a_hovered_row_renames_its_session_in_place_and_deletes_on_a_second_click() {
        let mut store = Store::default();
        store.apply("s0", AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        store.apply("s0", AgentEvent::Title("Old name".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, at: Option<&str>, pressed: bool, keys: Vec<Key>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed, ui.input.keys) = (centre.or(ui.input.cursor), pressed, keys);
            let opened = s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            (opened, ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>())
        };
        frame(&mut s, None, false, Vec::new());
        let (_, keys) = frame(&mut s, Some("session:s0"), false, Vec::new());
        assert!(keys.contains(&"rename:s0".to_string()) && keys.contains(&"delete:s0".to_string()), "a hovered row offers both: {keys:?}");
        assert_eq!(frame(&mut s, Some("rename:s0"), true, Vec::new()).0, None, "the pencil does not open the session");
        let (_, keys) = frame(&mut s, None, false, vec![Key::Shortcut("Ctrl+A".into()), Key::Text("New name".into())]);
        assert!(keys.contains(&"session-name".to_string()) && s.searching(), "the title turns into a field that takes the keys");
        frame(&mut s, None, false, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.did.take(), Some(Did::Rename("s0".into(), "New name".into())));
        frame(&mut s, Some("session:s0"), false, Vec::new());
        assert_eq!(frame(&mut s, Some("delete:s0"), true, Vec::new()).0, None);
        assert_eq!(s.did, None, "the first click on the bin only asks");
        frame(&mut s, Some("delete:s0"), true, Vec::new());
        assert_eq!(s.did.take(), Some(Did::Delete(vec!["s0".into()])));
    }

    #[test]
    fn f2_renames_and_delete_twice_deletes_the_selected_session() {
        let mut store = Store::default();
        store.apply("s0", AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        store.apply("s0", AgentEvent::Title("Old name".into()));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.toggle(&mut ui);
        let mut frame = |s: &mut Sessions, keys: Vec<Key>| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.keys) = (None, keys);
            s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>()
        };
        frame(&mut s, Vec::new());
        assert!(frame(&mut s, vec![Key::Named(NamedKey::F2)]).contains(&"session-name".to_string()), "F2 turns the title into a field");
        frame(&mut s, vec![Key::Shortcut("Ctrl+A".into()), Key::Text("New name".into())]);
        frame(&mut s, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(s.did.take(), Some(Did::Rename("s0".into(), "New name".into())));
        s.searching = true;
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did, None, "the first Delete only asks");
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did.take(), Some(Did::Delete(vec!["s0".into()])));
        frame(&mut s, vec![Key::Text("ol".into()), Key::Named(NamedKey::ArrowLeft)]);
        frame(&mut s, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!((s.did.take(), ui.inputs[s.input].text()), (None, "o".to_string()), "inside typed text Delete edits the search");
    }

    #[test]
    fn the_card_drags_by_its_header_resizes_from_an_edge_and_folds() {
        let mut store = Store::default();
        for id in ["s0", "s1"] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(cursor), pressed, down);
            let opened = s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            let fold = ui.access.iter().find(|a| a.key == "sessions-fold").map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap();
            (s.rect.unwrap(), fold, opened, ui.access.iter().any(|a| a.key == "sessions-search"))
        };
        let (home, ..) = frame(&mut s, Vec2::ZERO, false, false);
        let title = Vec2::new(home.x + 40.0, home.y + 24.0);
        frame(&mut s, title, true, true);
        let (moved, ..) = frame(&mut s, title + Vec2::new(200.0, 100.0), false, true);
        assert_eq!((moved.x - home.x, moved.y - home.y, moved.w, moved.h), (200.0, 100.0, home.w, home.h), "a drag on the header moves the card");
        frame(&mut s, title, false, false);
        let edge = Vec2::new(moved.x + moved.w - 2.0, moved.y + moved.h - 2.0);
        let (_, _, opened, _) = frame(&mut s, edge, true, true);
        assert_eq!((opened, s.pull), (None, Vec2::ONE), "a press on the corner takes hold of it and opens no session");
        let (grown, ..) = frame(&mut s, edge + Vec2::new(80.0, 60.0), false, true);
        assert_eq!((grown.x, grown.y, grown.w, grown.h), (moved.x, moved.y, moved.w + 80.0, moved.h + 60.0), "and the card grows with the drag");
        let (_, fold, _, listed) = frame(&mut s, edge, false, false);
        assert!(listed);
        frame(&mut s, fold, true, true);
        let (folded, fold, _, listed) = frame(&mut s, Vec2::ZERO, false, false);
        assert_eq!((folded.h, folded.w, listed), (60.0, grown.w, false), "folded, only the header is left");
        frame(&mut s, fold, true, true);
        let (open, _, _, listed) = frame(&mut s, Vec2::ZERO, false, false);
        assert_eq!((open.h, listed), (grown.h, true), "and it unfolds to the size it had");
    }

    #[test]
    fn a_scrolled_list_offers_a_way_back_to_the_top() {
        let mut store = Store::default();
        for i in 0..40 {
            store.apply(&format!("s{i}"), AgentEvent::Init { source: Source::External, folder: "C:\\work\\nova".into(), model: String::new(), mode: "auto".into() });
        }
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut frame = |s: &mut Sessions, cursor: Vec2, pressed: bool, wheel: f32| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.5);
            (ui.input.cursor, ui.input.pressed, ui.input.scroll) = (Some(cursor), pressed, wheel);
            let opened = s.build(&mut ui, &store, &[], &mut Config::default(), &[]);
            let back = ui.access.iter().find(|a| a.key == "sessions-top").map(|a| a.rect);
            (opened, back)
        };
        let middle = Vec2::new(150.0, 400.0);
        assert!(frame(&mut s, middle, false, 0.0).1.is_none(), "the list starts at its top");
        for _ in 0..3 {
            frame(&mut s, middle, false, -5.0);
        }
        let (_, back) = frame(&mut s, middle, false, 0.0);
        let back = back.expect("scrolled down, the button shows");
        let (opened, _) = frame(&mut s, Vec2::new(back.x + 4.0, back.y + 4.0), true, 0.0);
        assert_eq!((opened, s.scroll.target), (None, 0.0), "the click goes to the button, not the row under it");
    }

    fn folders(list: &[(&str, &str)]) -> Store {
        let mut store = Store::default();
        for (id, folder) in list {
            store.apply(id, AgentEvent::Init { source: Source::External, folder: folder.into(), model: String::new(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(id.to_uppercase()));
        }
        store
    }

    #[test]
    fn starred_sessions_lead_their_group_archived_ones_hide_and_groups_follow_the_list() {
        let (nova, tickr) = ("C:\\work\\nova", "C:\\work\\tickr");
        let mut store = folders(&[("a", nova), ("b", tickr), ("c", nova), ("d", tickr)]);
        let now = SystemTime::now();
        let ids = |store: &Store, starred: &[&str], hidden: &[&str]| {
            let (starred, hidden): (Vec<String>, Vec<String>) = (starred.iter().map(|s| s.to_string()).collect(), hidden.iter().map(|s| s.to_string()).collect());
            shelved(listed(store, "", 2, now), &starred, &hidden).iter().map(|a| a.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&store, &[], &[]), ["a", "b", "c", "d"]);
        assert_eq!(ids(&store, &["c"], &[]), ["c", "a", "b", "d"], "a starred session comes first");
        assert_eq!(ids(&store, &[], &["a"]), ["b", "c", "d"], "an archived one is left out");
        let list = shelved(listed(&store, "", 2, now), &["d".into()], &[]);
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "", &[], &HashSet::default(), None, &[])), [format!("[{tickr}] 2"), "d".into(), "b".into(), format!("[{nova}] 2"), "a".into(), "c".into()], "groups in the order of their first session, the star first within its group");
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "", &[], &HashSet::from_iter([Path::new(nova)]), None, &[])), [format!("[{tickr}] 2"), "d".into(), "b".into(), format!("[{nova}] 2 shut")], "a folded group keeps only its header");
        assert_eq!(shape(&grouped(&subs(&store), &list, &[], &Tree::default(), "", &[], &HashSet::default(), None, &[PathBuf::from(nova)]))[0], format!("[{nova}] 2"), "a folder dragged to the top stays there");
        store.apply("b", AgentEvent::Status(Status::NeedsPermission));
        assert_eq!(ids(&store, &["c"], &[]), ["b", "c", "a", "d"], "a permission request still leads the star");
        store.apply("a", AgentEvent::Status(Status::Error));
        assert_eq!(ids(&store, &[], &["a", "b"]), ["a", "b", "c", "d"], "archived sessions that need permission or failed stay in the list");
    }

    #[test]
    fn a_chat_that_moved_into_a_worktree_keeps_its_group_and_its_place() {
        let (nova, tree) = ("work/nova", "work/nova/.claude/worktrees/zz-fix");
        let mut store = folders(&[("a", nova), ("b", nova), ("c", "work/tickr"), ("d", tree)]);
        store.apply("a", AgentEvent::Init { source: Source::External, folder: tree.into(), model: String::new(), mode: "auto".into() });
        let list = listed(&store, "", 3, SystemTime::now());
        assert_eq!(list.iter().map(|a| folder(a)).collect::<Vec<_>>(), ["nova", "nova", "nova", "tickr"], "sorted by the project's name");
        let all = grouped_olds(vec![old("x", tree), old("y", nova)]);
        assert_eq!(all.iter().map(|g| (g.0.as_path(), g.1.len())).collect::<Vec<_>>(), [(Path::new(nova), 2)]);
        let rest: Vec<(&Path, Vec<&Old>)> = all.iter().map(|g| (g.0.as_path(), g.1.iter().collect())).collect();
        assert_eq!(shape(&grouped(&subs(&store), &list, &rest, &Tree::default(), "", &[], &HashSet::default(), None, &[])).iter().filter(|r| r.starts_with('[')).collect::<Vec<_>>(), ["[work/nova] 5", "[work/tickr] 1"]);
    }

    #[test]
    fn an_archived_folder_hides_its_chats_and_those_under_it_until_a_new_chat_starts_there() {
        let store = folders(&[("a", "/work/api"), ("b", "/work/api/docs"), ("c", "/work/api2"), ("d", "/work/api")]);
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        s.olds = Arc::new(vec![old("x", "/work/api"), old("y", "/work/web")]);
        let mut config = Config { group_sessions: true, ..Config::default() };
        let mut frame = |s: &mut Sessions, store: &Store, config: &mut Config, at: Option<&str>, pressed: bool| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed) = (centre.or(ui.input.cursor), pressed);
            s.build(&mut ui, store, &[], config, &[]);
            ui.access.iter().filter_map(|a| a.key.strip_prefix("session:").map(String::from)).collect::<HashSet<_>>()
        };
        let set = |ids: &[&str]| ids.iter().map(|i| i.to_string()).collect::<HashSet<_>>();
        assert_eq!(frame(&mut s, &store, &mut config, None, false), set(&["a", "b", "c", "d"]));
        frame(&mut s, &store, &mut config, Some("group:/work/api"), false);
        frame(&mut s, &store, &mut config, Some("group-archive:/work/api"), true);
        assert_eq!(config.archived_folders.iter().map(|f| f.0.as_path()).collect::<Vec<_>>(), [Path::new("/work/api")]);
        assert_eq!(frame(&mut s, &store, &mut config, None, false), set(&["c"]), "not the folder whose name only starts the same");
        assert!(std::mem::take(&mut s.restage) && s.hidden(&config).into_iter().collect::<HashSet<_>>() == set(&["a", "b", "d", "x"]), "past sessions and strands go too");
        let mut keys = |s: &mut Sessions, config: &mut Config, press: Option<&str>| {
            press.into_iter().for_each(|k| _ = frame(s, &store, config, Some(k), true));
            (0..9).for_each(|_| _ = frame(s, &store, config, None, false));
            s.laid.as_ref().unwrap().rows(&store).iter().filter_map(Row::key).collect::<Vec<_>>()
        };
        let last = |k: &[String]| k.last().cloned().unwrap();
        assert_eq!(last(&keys(&mut s, &mut config, None)), format!("group:{ARCHIVED}"), "its group is last and starts shut");
        assert_eq!(last(&keys(&mut s, &mut config, Some(&format!("group:{ARCHIVED}")))), "folder:archived:/work/api");
        let open = keys(&mut s, &mut config, Some("folder:archived:/work/api"));
        assert_eq!(open[open.len() - 3..].iter().filter(|k| k.starts_with("chat:")).count(), 2, "{open:?}");
        assert_eq!(last(&open), "folder:archived:/work/api\ndocs", "a folder under it keeps its own caret");
        assert_eq!(last(&keys(&mut s, &mut config, Some("folder:archived:/work/api\ndocs"))), "chat:b");
        keys(&mut s, &mut config, Some(&format!("group:{ARCHIVED}")));
        frame(&mut s, &store, &mut config, Some("sessions-archived"), true);
        assert_eq!(frame(&mut s, &store, &mut config, None, false).len(), 4, "the eye shows them");
        assert!(!s.laid.as_ref().unwrap().folders.iter().any(|f| f.0 == Path::new(ARCHIVED)), "in their usual place, so not twice");
        frame(&mut s, &store, &mut config, Some("sessions-archived"), true);
        let mut store = store;
        store.apply("a", AgentEvent::Status(Status::NeedsPermission));
        assert_eq!(frame(&mut s, &store, &mut config, None, false), set(&["a", "c"]), "a permission request still shows");
        config.archived_folders[0].1 -= 60;
        store.apply("e", AgentEvent::Init { source: Source::External, folder: "/work/api/docs".into(), model: String::new(), mode: "auto".into() });
        frame(&mut s, &store, &mut config, None, false);
        assert!(config.archived_folders.is_empty(), "a new chat in a folder under it brings the whole folder back");
        assert_eq!(frame(&mut s, &store, &mut config, None, false).len(), 5);
    }

    #[test]
    fn running_chats_sit_under_active_work_until_they_rest() {
        let mut store = folders(&[("a", "/work/api"), ("b", "/work/api"), ("c", "/work/web")]);
        store.apply("c", AgentEvent::Status(Status::Working));
        store.apply("a", AgentEvent::Subagent { id: "helper".into(), title: "helper".into(), model: None });
        store.apply("helper", AgentEvent::Status(Status::Working));
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut config = Config { group_sessions: true, ..Config::default() };
        let mut frame = |s: &mut Sessions, store: &Store, dt: f32| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, dt);
            s.build(&mut ui, store, &[], &mut config, &[]);
            ui.access.iter().filter_map(|a| a.key.strip_prefix("group:").or(a.key.strip_prefix("session:")).map(String::from)).collect::<Vec<_>>()
        };
        let keys = frame(&mut s, &store, 0.1);
        assert!(keys[0] == ACTIVE && keys[3].starts_with('/'), "{keys:?}");
        assert!(keys[1..3].contains(&"a".into()) && keys[1..3].contains(&"c".into()) && keys.contains(&"/work/web".into()), "a busy subagent counts, and the folders stay: {keys:?}");
        store.apply("c", AgentEvent::Status(Status::NeedsPermission));
        assert!(frame(&mut s, &store, 0.1)[1..3].contains(&"c".into()), "waiting on you is still active");
        for id in ["c", "helper"] {
            store.apply(id, AgentEvent::Status(Status::Waiting));
        }
        assert_eq!(frame(&mut s, &store, 1.0)[0], ACTIVE, "a short rest between turns moves nothing");
        let keys = frame(&mut s, &store, LINGER);
        assert!(!keys.contains(&ACTIVE.into()) && keys.len() == 5, "{keys:?}");
    }

    #[test]
    fn a_dragged_folder_lands_before_the_one_it_was_dropped_on() {
        let (a, b, c) = (Path::new("/w/a"), Path::new("/w/b"), Path::new("/w/c"));
        let names = |v: Vec<PathBuf>| v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>().join("");
        assert_eq!(names(reorder(&[a, b, c], c, Some(a))), "cab");
        assert_eq!(names(reorder(&[a, b, c], a, None)), "bca");
        assert_eq!(names(reorder(&[a, b, c], b, Some(b))), "abc", "dropped on itself it stays");
    }

    #[test]
    fn ctrl_toggles_shift_picks_a_range_from_the_last_pick_and_both_add_a_range() {
        let order = ["a", "b", "c", "d", "e"];
        let (mut picked, mut anchor) = (Vec::new(), None);
        let mut go = |id: &str, ctrl: bool, shift: bool| {
            pick(&mut picked, &mut anchor, &order, id, ctrl, shift);
            picked.clone()
        };
        assert_eq!(go("b", true, false), ["b"]);
        assert_eq!(go("d", false, true), ["b", "c", "d"]);
        assert_eq!(go("a", true, true), ["b", "c", "d", "a"], "Ctrl+Shift adds the range");
        assert_eq!(go("c", true, false), ["b", "d", "a"], "Ctrl on a picked row drops it");
        assert_eq!(go("e", false, true), ["c", "d", "e"], "Shift replaces the picks with the range from the last Ctrl pick");
        let (mut picked, mut anchor) = (Vec::new(), Some("gone".to_string()));
        pick(&mut picked, &mut anchor, &order, "b", false, true);
        assert_eq!((picked, anchor.as_deref()), (vec!["b".to_string()], Some("b")), "with no anchor left Shift picks the row alone");
    }

    #[test]
    fn the_delete_notice_names_one_session_or_counts_many() {
        assert_eq!(deleted(1, &[], false), (true, "Moved the session to the Recycle Bin".into()));
        assert!(deleted(1, &[], true).1.contains("cloud"));
        assert_eq!(deleted(1, &["Stop the session before deleting it"], false), (false, "Stop the session before deleting it".into()));
        assert_eq!(deleted(3, &[], false), (true, "Moved 3 sessions to the Recycle Bin".into()));
        assert_eq!(deleted(3, &["Stop the session before deleting it"], false), (false, "Deleted 2 of 3: Stop the session before deleting it".into()));
    }

    #[test]
    fn picked_rows_delete_together_after_one_more_click_or_press() {
        let store = folders(&[("s0", "C:\\work\\nova"), ("s1", "C:\\work\\nova"), ("s2", "C:\\work\\nova"), ("s3", "C:\\work\\tickr")]);
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut config = Config::default();
        let mut frame = |s: &mut Sessions, at: Option<&str>, mods: winit::keyboard::ModifiersState, keys: Vec<Key>| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed, ui.input.keys, ui.input.mods) = (centre.or(Some(Vec2::ZERO)), centre.is_some(), keys, mods);
            s.build(&mut ui, &store, &[], &mut config, &[]);
            ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>()
        };
        let none = winit::keyboard::ModifiersState::empty();
        let order: Vec<String> = frame(&mut s, None, none, Vec::new()).into_iter().filter_map(|k| k.strip_prefix("session:").map(String::from)).collect();
        assert_eq!(order.len(), 4);
        frame(&mut s, Some(&format!("session:{}", order[0])), winit::keyboard::ModifiersState::CONTROL, Vec::new());
        let keys = frame(&mut s, Some(&format!("session:{}", order[2])), winit::keyboard::ModifiersState::SHIFT, Vec::new());
        assert_eq!(s.picked, order[..3], "Ctrl picks a row and Shift the rows down to the next");
        assert!(keys.contains(&"sessions-delete-picked".to_string()) && s.did.is_none(), "no session opens and the Delete N bar shows");
        frame(&mut s, Some("sessions-delete-picked"), none, Vec::new());
        assert_eq!(s.did, None, "the first click only asks");
        frame(&mut s, Some("sessions-delete-picked"), none, Vec::new());
        assert_eq!(s.did.take(), Some(Did::Delete(order[..3].to_vec())));
        s.searching = true;
        frame(&mut s, None, none, vec![Key::Shortcut("Ctrl+A".into())]);
        assert_eq!(s.picked.len(), 4, "Ctrl+A picks every listed session");
        frame(&mut s, None, none, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did, None);
        frame(&mut s, None, none, vec![Key::Named(NamedKey::Delete)]);
        assert_eq!(s.did.take().map(|d| matches!(d, Did::Delete(ids) if ids.len() == 4)), Some(true));
        frame(&mut s, None, none, vec![Key::Shortcut("Ctrl+A".into())]);
        drop(frame);
        s.escape(&mut ui);
        assert!(s.picked.is_empty() && s.open, "Esc drops the picks first");
        config.group_sessions = true;
        s.collapsed = vec![PathBuf::from("C:\\work\\nova")];
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
        (ui.input.cursor, ui.input.pressed, ui.input.keys, ui.input.mods) = (Some(Vec2::ZERO), false, vec![Key::Shortcut("Ctrl+A".into())], none);
        s.build(&mut ui, &store, &[], &mut config, &[]);
        assert_eq!(s.picked, ["s3"], "Ctrl+A skips the sessions inside a folded group");
    }

    #[test]
    fn a_row_stars_and_archives_its_session_and_the_header_groups_and_shows_the_archive() {
        let store = folders(&[("s0", "C:\\work\\nova"), ("s1", "C:\\work\\tickr")]);
        let mut ui = Ui::new();
        let mut s = Sessions::new(&mut ui);
        s.open = true;
        let mut config = Config::default();
        let mut frame = |s: &mut Sessions, config: &mut Config, at: Option<&str>, pressed: bool| {
            let centre = at.and_then(|key| ui.access.iter().find(|a| a.key == key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.1);
            (ui.input.cursor, ui.input.pressed) = (centre.or(ui.input.cursor), pressed);
            s.build(&mut ui, &store, &[], config, &[]);
            ui.access.iter().map(|a| a.key.clone()).collect::<Vec<_>>()
        };
        frame(&mut s, &mut config, None, false);
        assert!(frame(&mut s, &mut config, Some("session:s0"), false).contains(&"star:s0".to_string()));
        frame(&mut s, &mut config, Some("star:s0"), true);
        assert_eq!(config.starred, ["s0"]);
        frame(&mut s, &mut config, None, false);
        frame(&mut s, &mut config, Some("session:s0"), false);
        frame(&mut s, &mut config, Some("archive:s0"), true);
        assert_eq!((config.archived.as_slice(), s.did.take()), (["s0".to_string()].as_slice(), Some(Did::Hidden)));
        assert!(!frame(&mut s, &mut config, None, false).contains(&"session:s0".to_string()), "an archived session leaves the list");
        assert_eq!(s.hidden(&config), ["s0"], "and the scene");
        frame(&mut s, &mut config, Some("sessions-archived"), true);
        assert!(frame(&mut s, &mut config, None, false).contains(&"session:s0".to_string()) && s.hidden(&config).is_empty(), "the eye shows the archive again");
        frame(&mut s, &mut config, Some("sessions-group"), true);
        let keys = frame(&mut s, &mut config, None, false);
        assert!(config.group_sessions && keys.contains(&"group:C:\\work\\nova".to_string()), "{keys:?}");
        frame(&mut s, &mut config, Some("group:C:\\work\\nova"), true);
        assert!(frame(&mut s, &mut config, None, false).contains(&"session:s0".to_string()), "the rows shrink away over a moment");
        frame(&mut s, &mut config, None, false);
        let keys = frame(&mut s, &mut config, None, false);
        assert!(!keys.contains(&"session:s0".to_string()) && keys.contains(&"session:s1".to_string()), "a header click folds its group");
    }
}
