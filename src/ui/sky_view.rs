use super::inspect::Taken;
use super::vault_card::{title, DEMO, NO_FOLDER};
use super::*;
use crate::ui::theme::{NOTE_NEW, NOTE_TINTS};
use crate::ui::{HEAD, RULE};
use crate::atlas::{self, Atlas, Node};
use crate::scene::galaxy::{self, Dot, Galaxy, Link};
use crate::scene::srgb;
use crate::vault::{self, Place};
use glam::{Mat4, Vec3};

const BLINK: f32 = 4.0;
const DAY: u64 = 86_400;
const NEW_DAYS: u64 = 3;
const NEAR: f32 = 9.0;
const WAIT: f32 = 0.3;
const LATE: u64 = 60;
const SETTLE: f32 = 2.0;
const KEEP: f32 = 0.5;
const MOST_NAMES: usize = 160;
const FOCAL: f32 = 1.207_106_8;
const DATES: [(&str, u64); 5] = [("Any date", 0), ("Last 24 hours", 1), ("Last 7 days", 7), ("Last 30 days", 30), ("Last year", 365)];
const GHOST: &str = "Search your notes";
const SEEN: &str = "\u{E890}";
const UNSEEN: &str = "\u{ED1A}";
const TOP_LEVEL: &str = "Top level";
const NO_MATCH: &str = "No note matches";
const SHOW_ALL: &str = "Show every note";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Which {
    Folder,
    Tag,
    Date,
    Show,
    Hide,
}

#[derive(Clone)]
enum Row {
    Still,
    Place(PathBuf),
    Folder(Option<String>),
    Tag(Option<String>),
    Days(u64),
    Show(bool, bool),
    Hiding,
    Hide(Option<String>),
}

struct Seg {
    which: Which,
    key: &'static str,
    label: String,
    text: String,
    on: bool,
    live: bool,
    tip: String,
    w: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Pick {
    folder: Option<String>,
    tag: Option<String>,
    days: u64,
    fresh: bool,
    important: bool,
}

type Sorted = (Pick, usize, bool, Vec<PathBuf>, u64);

pub struct Sky {
    pub input: usize,
    pub typing: bool,
    usable: bool,
    count: String,
    seg_w: [Glide; 4],
    pub t: f32,
    pub lens: Mat4,
    pub fly: Option<Vec<(Vec3, f32)>>,
    pub range: (f32, f32),
    pub reach: f32,
    pub stale: bool,
    pub galaxy: Galaxy,
    menu: Option<(Which, Rect, Menu)>,
    pick: Pick,
    load: atlas::Shared,
    atlas: Arc<Atlas>,
    stamp: u64,
    by_path: HashMap<String, usize>,
    order: Vec<usize>,
    lit: Vec<bool>,
    shown: Vec<bool>,
    groups_lit: Vec<bool>,
    sorted: Option<Sorted>,
    goals: Vec<f32>,
    link_goals: Vec<f32>,
    at: Option<usize>,
    pos: usize,
    hover: Option<usize>,
    open: Option<usize>,
    opened: Option<PathBuf>,
    blinks: Vec<(usize, f32)>,
    names: HashMap<usize, f32>,
    spots: Vec<(Rect, usize)>,
    asked: String,
    enter: bool,
    since: f32,
    seen: HashMap<String, (u32, u32)>,
    refresh: Option<f32>,
    loaded: bool,
    kept: (Pick, String, Option<PathBuf>),
    root: Option<PathBuf>,
    keep_at: Option<f32>,
    bar: Rect,
    left: bool,
    held: Option<Arc<Vec<vault::Hit>>>,
}

fn under(group: &str, folder: &str) -> bool {
    group == folder || (!folder.is_empty() && group.strip_prefix(folder).is_some_and(|r| r.starts_with('/')))
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let plain = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string();
    let (root, path) = (plain(root), plain(path));
    let head = path.get(..root.len()).filter(|h| if cfg!(windows) { h.eq_ignore_ascii_case(&root) } else { *h == root })?;
    path[head.len()..].strip_prefix('/').map(String::from)
}

fn folder_name(folder: &str) -> &str {
    if folder.is_empty() { TOP_LEVEL } else { folder }
}

fn folders(atlas: &Atlas) -> Vec<(String, usize)> {
    let mut all: BTreeMap<Vec<&str>, usize> = BTreeMap::new();
    for g in atlas.groups.iter().filter(|g| g.notes > 0) {
        let parts: Vec<&str> = g.name.split('/').collect();
        if parts.len() > 1 {
            *all.entry(parts[..1].to_vec()).or_default() += g.notes;
        }
        *all.entry(parts).or_default() += g.notes;
    }
    all.into_iter().map(|(p, n)| (p.join("/"), n)).collect()
}

fn hides(hidden: &[PathBuf], root: &Path, group: &str) -> bool {
    hidden.iter().any(|h| if h == root { group.is_empty() } else { relative(root, h).is_some_and(|h| under(group, &h)) })
}

fn toggle_hidden(hidden: &mut Vec<PathBuf>, root: &Path, folder: &str, all: &[(String, usize)]) {
    let full = |f: &str| if f.is_empty() { root.to_path_buf() } else { f.split('/').fold(root.to_path_buf(), |d, n| d.join(n)) };
    let within = |h: &PathBuf, f: &str| if f.is_empty() { h == root } else { relative(root, h).is_some_and(|h| under(&h, f)) };
    if !hides(hidden, root, folder) {
        hidden.retain(|h| !within(h, folder));
        return hidden.push(full(folder));
    }
    let top = folder.split_once('/').map(|p| p.0).filter(|t| hidden.contains(&full(t)));
    hidden.retain(|h| !within(h, folder));
    if let Some(top) = top {
        hidden.retain(|h| *h != full(top));
        hidden.extend(all.iter().filter(|(f, _)| f != top && f != folder && under(f, top)).map(|(f, _)| full(f)));
    }
}

fn around(balls: impl Iterator<Item = (Vec3, f32)> + Clone) -> Option<(Vec3, f32)> {
    let low = balls.clone().map(|(p, r)| p - Vec3::splat(r)).reduce(Vec3::min)?;
    let high = balls.clone().map(|(p, r)| p + Vec3::splat(r)).reduce(Vec3::max)?;
    let centre = (low + high) * 0.5;
    Some((centre, balls.map(|(p, r)| p.distance(centre) + r).fold(1.0, f32::max)))
}

fn step(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn base(n: &Node) -> f32 {
    0.55 + 1.1 * n.weight()
}

impl Which {
    fn owns(self, menu: Which) -> bool {
        menu == self || (menu == Which::Hide && self == Which::Folder)
    }
}

impl Pick {
    fn any(&self) -> bool {
        *self != Pick::default()
    }

    fn takes(&self, n: &Node, group: &str, now: u64) -> bool {
        let within = |days: u64| n.at + days * DAY >= now;
        self.folder.as_ref().is_none_or(|f| under(group, f))
            && self.tag.as_ref().is_none_or(|t| n.tags.contains(t))
            && (self.days == 0 || within(self.days))
            && (!self.fresh || within(NEW_DAYS))
            && (!self.important || n.important())
    }

    fn json(&self) -> Value {
        serde_json::json!({"folder": self.folder, "tag": self.tag, "days": self.days, "new": self.fresh, "important": self.important})
    }

    fn read(v: &Value) -> Pick {
        let text = |k: &str| v[k].as_str().map(String::from);
        let days = v["days"].as_u64().filter(|d| DATES.iter().any(|x| x.1 == *d)).unwrap_or(0);
        Pick { folder: text("folder"), tag: text("tag"), days, fresh: v["new"] == true, important: v["important"] == true && v["new"] != true }
    }
}

impl Sky {
    pub fn new(input: usize) -> Sky {
        Sky {
            input,
            typing: false,
            usable: false,
            count: String::new(),
            seg_w: Default::default(),
            t: 0.0,
            lens: Mat4::IDENTITY,
            fly: None,
            range: (1.5, 200.0),
            reach: 1.0,
            stale: false,
            galaxy: Galaxy::default(),
            menu: None,
            pick: Pick::default(),
            load: Default::default(),
            atlas: Default::default(),
            stamp: 0,
            by_path: HashMap::new(),
            order: Vec::new(),
            lit: Vec::new(),
            shown: Vec::new(),
            groups_lit: Vec::new(),
            sorted: None,
            goals: Vec::new(),
            link_goals: Vec::new(),
            at: None,
            pos: 0,
            hover: None,
            open: None,
            opened: None,
            blinks: Vec::new(),
            names: HashMap::new(),
            spots: Vec::new(),
            asked: String::new(),
            enter: false,
            since: 0.0,
            seen: HashMap::new(),
            refresh: None,
            loaded: false,
            kept: Default::default(),
            root: None,
            keep_at: None,
            bar: Rect::default(),
            left: true,
            held: None,
        }
    }

    pub(super) fn open_menu(&self) -> Option<&Menu> {
        self.menu.as_ref().map(|m| &m.2)
    }

    fn narrow(&self) -> bool {
        self.pick.any() || !self.asked.is_empty()
    }

    fn project(&self, p: Vec3, size: Vec2) -> Option<(Vec2, f32)> {
        let c = self.lens * p.extend(1.0);
        (c.w > 0.15).then(|| (Vec2::new((c.x / c.w * 0.5 + 0.5) * size.x, (0.5 - c.y / c.w * 0.5) * size.y), c.w))
    }

    fn star_px(&self, i: usize, depth: f32, size: Vec2, scale: f32) -> f32 {
        (self.galaxy.dots[i].size * FOCAL * size.y / depth).clamp(1.15 * scale, 11.0 * scale)
    }

    pub fn star_at(&self, p: Vec2, size: Vec2, scale: f32) -> Option<usize> {
        if let Some(s) = self.spots.iter().find(|s| s.0.contains(p)) {
            return Some(s.1);
        }
        let near = |i: usize| {
            let (at, depth) = self.project(self.atlas.nodes[i].pos, size)?;
            let off = at.distance(p);
            (off <= (self.star_px(i, depth, size, scale) * 1.6).max(10.0 * scale)).then_some((off, i))
        };
        (0..self.atlas.nodes.len().min(self.galaxy.dots.len())).filter(|i| self.shown[*i]).filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }

    pub fn hovered(&self) -> Option<Vec3> {
        self.hover.and_then(|i| self.atlas.nodes.get(i)).map(|n| n.pos)
    }

    pub fn framed(&self, balls: &[(Vec3, f32)], view: Mat4, size: Vec2) -> (Vec3, f32) {
        let (top, low) = (size.y * 0.08, size.y * 0.12);
        let tall = std::f32::consts::FRAC_PI_8.tan();
        let fits = Vec2::new(tall * size.x / size.y, tall * (1.0 - (top + low) / size.y)) * 0.94;
        let turned: Vec<(Vec3, f32)> = balls.iter().map(|b| (view.transform_vector3(b.0), b.1)).collect();
        let middle = around(turned.iter().copied()).map_or(Vec3::ZERO, |a| a.0);
        let dist = turned.iter().map(|(p, r)| {
            let off = *p - middle;
            ((off.x.abs() + r) / fits.x).max((off.y.abs() + r) / fits.y) + off.z
        }).fold(NEAR, f32::max);
        let lift = Vec3::Y * dist * tall * (top - low) / size.y;
        (view.inverse().transform_vector3(middle + lift), dist)
    }

    fn flash(&mut self, path: &str, now: f32) {
        if let Some(i) = self.by_path.get(&path.to_lowercase()).copied() {
            self.blinks.retain(|b| b.0 != i);
            self.blinks.push((i, now));
        }
    }

    fn home(&self) -> Option<Vec<(Vec3, f32)>> {
        let balls = |all: bool| -> Vec<(Vec3, f32)> { self.atlas.groups.iter().enumerate().filter(|(k, g)| g.notes > 0 && (all || self.groups_lit.get(*k) == Some(&true))).map(|(_, g)| (g.pos, g.radius)).collect() };
        [balls(false), balls(true)].into_iter().find(|b| !b.is_empty())
    }

    fn adopt(&mut self, atlas: Arc<Atlas>, now: f32) {
        if Arc::ptr_eq(&atlas, &self.atlas) || *atlas == *self.atlas {
            return;
        }
        let moved = atlas.place.root != self.atlas.place.root;
        let old = std::mem::replace(&mut self.atlas, atlas);
        let a = self.atlas.clone();
        let index = std::mem::take(&mut self.by_path);
        let before = |i: usize| index.get(&a.nodes[i].path.to_lowercase()).copied().filter(|_| !moved);
        let (stamp, today) = (self.stamp + 1, crate::context::now());
        let mut tops: Vec<&str> = a.groups.iter().map(|g| g.name.split('/').next().unwrap_or_default()).collect();
        tops.dedup();
        let dots = a.nodes.iter().enumerate().map(|(i, n)| {
            let top = a.groups[n.group].name.split('/').next().unwrap_or_default();
            let hue = tops.iter().position(|t| *t == top).unwrap_or(0) % NOTE_TINTS.len();
            let color = srgb(if n.at + NEW_DAYS * DAY >= today { NOTE_NEW } else { NOTE_TINTS[hue] });
            Dot { pos: galaxy::point(n.pos), size: 0.085 + 0.2 * n.weight(), color: color.to_array(), glow: before(i).and_then(|k| self.galaxy.dots.get(k)).map_or(0.0, |d| d.glow) }
        }).collect();
        let links = a.lines.iter().map(|&(x, y, n)| Link { from: galaxy::point(a.groups[x].pos), glow: 0.0, to: galaxy::point(a.groups[y].pos), width: (n as f32).ln().min(4.0) * 0.5 }).collect();
        let news: Vec<usize> = (0..a.nodes.len()).filter(|&i| !old.nodes.is_empty() && !moved && before(i).is_none_or(|k| old.nodes[k].at != a.nodes[i].at)).collect();
        let place: HashMap<&str, usize> = a.nodes.iter().enumerate().map(|(i, n)| (n.path.as_str(), i)).collect();
        let carry = |i: usize| old.nodes.get(i).filter(|_| !moved).and_then(|n| place.get(n.path.as_str())).copied();
        self.at = self.at.and_then(carry);
        self.blinks = self.blinks.iter().filter_map(|b| Some((carry(b.0)?, b.1))).filter(|b| !news.contains(&b.0)).collect();
        self.blinks.extend(news.into_iter().take(64).map(|i| (i, now)));
        self.names = self.names.iter().filter_map(|(i, t)| Some((carry(*i)?, *t))).collect();
        self.by_path = a.nodes.iter().enumerate().map(|(i, n)| (n.path.to_lowercase(), i)).collect();
        (self.stamp, self.hover, self.open, self.sorted) = (stamp, None, None, None);
        self.opened = None;
        self.spots.clear();
        self.galaxy.load(dots, links);
        self.reach = a.reach().max(1.0);
        if old.nodes.is_empty() || moved {
            self.sort(&[], None, true);
            self.fly = self.home();
        }
        self.range = (1.5, self.reach * 6.0 + 20.0);
    }

    fn sort(&mut self, hidden: &[PathBuf], hits: Option<&Arc<Vec<vault::Hit>>>, calm: bool) {
        let want = (self.pick.clone(), hits.map_or(0, |h| Arc::as_ptr(h) as usize), hits.is_some(), hidden.to_vec(), self.stamp);
        if self.sorted.as_ref() == Some(&want) {
            return;
        }
        self.held = hits.cloned();
        let (a, now) = (self.atlas.clone(), crate::context::now());
        let off: Vec<bool> = a.groups.iter().map(|g| hides(hidden, &a.place.root, &g.name)).collect();
        self.shown = a.nodes.iter().map(|n| !off[n.group]).collect();
        let fits = |i: usize| self.shown[i] && self.pick.takes(&a.nodes[i], &a.groups[a.nodes[i].group].name, now);
        let mut seen = HashSet::new();
        self.order = match hits {
            Some(h) => {
                let asked = self.asked.to_lowercase();
                let named = |i: &usize| {
                    let name = a.nodes[*i].name().to_lowercase();
                    if name == asked { 0 } else { 1 + !asked.split_whitespace().all(|w| name.contains(w)) as u8 }
                };
                let mut all: Vec<usize> = h.iter().filter_map(|h| self.by_path.get(&h.path.to_lowercase()).copied()).filter(|&i| seen.insert(i) && fits(i)).collect();
                all.sort_by_cached_key(named);
                all
            }
            None => {
                let mut all: Vec<usize> = (0..a.nodes.len()).filter(|&i| fits(i)).collect();
                all.sort_by(|x, y| a.nodes[*y].weight().total_cmp(&a.nodes[*x].weight()).then(a.nodes[*y].at.cmp(&a.nodes[*x].at)).then_with(|| a.nodes[*x].path.cmp(&a.nodes[*y].path)));
                all
            }
        };
        self.lit = vec![false; a.nodes.len()];
        self.groups_lit = vec![false; a.groups.len()];
        for &i in &self.order {
            (self.lit[i], self.groups_lit[a.nodes[i].group]) = (true, true);
        }
        if !calm {
            self.at = self.at.filter(|i| self.lit[*i]);
            self.pos = self.at.and_then(|i| self.order.iter().position(|k| *k == i)).unwrap_or(0);
            self.sorted = Some(want);
        }
    }

    fn aim(&mut self, dt: f32, now: f32, still: bool, narrow: bool) {
        let a = &self.atlas;
        self.goals.clear();
        self.goals.extend(a.nodes.iter().enumerate().map(|(i, n)| {
            let b = base(n);
            let glow = match (self.shown[i], self.lit[i], narrow) {
                (false, ..) => return 0.0,
                (_, false, _) => b * 0.07,
                (_, true, true) => (b * 1.5).max(1.1),
                _ => b,
            };
            if self.open == Some(i) { (glow * 1.6).max(2.4) } else if self.hover == Some(i) || self.at == Some(i) { (glow * 1.5).max(1.4) } else { glow }
        }));
        let seen = |k: usize| self.groups_lit[k] as u8 as f32;
        let thin = (40.0 / a.lines.len().max(1) as f32).sqrt().clamp(0.35, 1.0);
        self.link_goals.clear();
        self.link_goals.extend(a.lines.iter().map(|&(x, y, n)| (0.045 + 0.035 * (n as f32).ln()) * thin * seen(x) * seen(y) * if narrow { 0.5 } else { 1.0 }));
        self.blinks.retain(|b| now - b.1 < BLINK);
        let blinks: Vec<(usize, f32)> = self.blinks.iter().filter(|b| self.shown.get(b.0) == Some(&true)).map(|b| (b.0, galaxy::blink(now - b.1, BLINK, still))).collect();
        self.galaxy.update(if still { 10.0 } else { dt }, &self.goals, &self.link_goals, &blinks);
        self.galaxy.moving |= !self.blinks.is_empty();
    }

    pub fn animating(&self) -> bool {
        self.t > 0.0 && (self.t < 1.0 || self.galaxy.moving)
    }

    fn watch(&mut self, store: &Store, root: &Path, now: f32) {
        let (first, today) = (self.seen.is_empty(), crate::context::now());
        for a in &store.agents {
            let before = match self.seen.get_mut(&a.id) {
                Some(n) if *n == (a.steps_total, a.edits) => continue,
                Some(n) => std::mem::replace(n, (a.steps_total, a.edits)),
                None => {
                    self.seen.insert(a.id.clone(), (a.steps_total, a.edits));
                    if first { (a.steps_total, a.edits) } else { (0, 0) }
                }
            };
            let new = |now: u32, then: u32| (now.saturating_sub(then) as usize).min(8);
            let edited = a.steps.iter().rev().filter(|s| s.change.is_some()).take(new(a.edits, before.1));
            for s in a.steps.iter().rev().take(new(a.steps_total, before.0)).chain(edited) {
                let told = if s.path.is_empty() { s.arg.as_str() } else { s.path.as_str() };
                let arg = s.change.as_ref().map_or(told, |c| c.path.as_str());
                if arg.is_empty() || arg.contains('\n') {
                    continue;
                }
                let Some(path) = relative(root, &a.folder.join(arg)) else { continue };
                if s.at + LATE >= today {
                    self.flash(&path, now);
                }
                if s.change.is_some() || matches!(s.tool.as_str(), "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
                    self.refresh = Some(now + SETTLE);
                }
            }
        }
    }
}

impl Shell {
    pub fn in_vault(&self) -> bool {
        self.config.layout == "vault"
    }

    pub fn sky_star(&self, ui: &Ui, p: Vec2) -> Option<usize> {
        if !self.in_vault() || ui.over_ui(p) || self.blocks_hover() { None } else { self.sky.star_at(p, ui.size, ui.scale) }
    }

    pub fn sky_open(&mut self, ui: &mut Ui, i: usize) {
        let Some(n) = self.sky.atlas.nodes.get(i) else { return };
        let (root, rel) = (self.sky.atlas.place.root.clone(), n.path.clone());
        let line = (!self.sky.asked.is_empty()).then(|| vault::lock(&self.vault).sky.hits.iter().find(|h| h.path == rel).map(|h| h.line)).flatten();
        self.sky.at = Some(i);
        self.sky.pos = self.sky.order.iter().position(|k| *k == i).unwrap_or(self.sky.pos);
        self.sky.flash(&rel, ui.time);
        self.vault_view.root = Some(root.clone());
        self.vault_view.open = None;
        self.focus_on(ui, "", Panel { vault: true, ..Panel::default() });
        if let Some(mut p) = self.panels.pop() {
            self.memory_show(ui, &mut p, Some((rel.split('/').fold(root, |d, n| d.join(n)), false)));
            p.file.iter_mut().for_each(|f| f.at = line.filter(|l| *l > 1));
            (p.row, p.expanded) = (None, true);
            self.panels.push(p);
        }
    }

    fn sky_go(&mut self, ui: &mut Ui, by: i32) {
        let s = &mut self.sky;
        let Some(last) = s.order.len().checked_sub(1) else { return };
        s.pos = if s.at.is_none() { 0 } else { (s.pos as i32 + by).clamp(0, last as i32) as usize };
        let i = s.order[s.pos];
        if by == 0 && s.at == Some(i) {
            return self.sky_open(ui, i);
        }
        s.at = Some(i);
        s.fly = Some(vec![(s.atlas.nodes[i].pos, 0.0)]);
    }

    fn sky_keep(&mut self, ui: &Ui, now: bool) {
        let query = ui.inputs[self.sky.input].text();
        let root = &self.sky.root;
        if self.sky.loaded && (self.sky.kept.0 != self.sky.pick || self.sky.kept.1 != query || self.sky.kept.2 != *root) {
            let due = *self.sky.keep_at.get_or_insert(ui.time + KEEP);
            if now || ui.time >= due {
                let mut v = self.sky.pick.json();
                v["query"] = query.clone().into();
                v["place"] = root.as_ref().map(|r| r.to_string_lossy()).into();
                (self.sky.kept, self.sky.keep_at) = ((self.sky.pick.clone(), query, root.clone()), None);
                self.sessions.keep_vault(v);
            }
        } else {
            self.sky.keep_at = None;
        }
    }

    pub(super) fn sky_save(&mut self, ui: &Ui) {
        self.sky_keep(ui, true);
    }

    pub(super) fn sky(&mut self, ui: &mut Ui, store: &Store) -> Option<Action> {
        let on = self.in_vault();
        let dt = ui.motion_dt() / SLOW;
        self.sky.t = (self.sky.t + if on { dt } else { -dt }).clamp(0.0, 1.0);
        self.sky.galaxy.shown = bezier(EASE, self.sky.t);
        let touched = std::mem::take(&mut vault::lock(&self.vault).touched);
        if self.sky.t <= 0.0 {
            self.sky.seen.clear();
            self.sky.left = true;
            (self.sky.typing, self.sky.menu, self.sky.hover) = (false, None, None);
            return None;
        }
        if on && std::mem::take(&mut self.sky.left) {
            self.sky.stale = true;
            for p in self.panels.iter_mut().filter(|p| p.fresh() && !p.sent && ui.inputs[p.input].text().is_empty()) {
                p.closing = true;
            }
            self.open &= self.panels.last().is_some_and(|p| !p.closing);
        }
        if !std::mem::replace(&mut self.sky.loaded, true) {
            let v = self.sessions.vault_view();
            let query = v["query"].as_str().unwrap_or_default().to_string();
            self.sky.pick = Pick::read(&v);
            ui.set_input(self.sky.input, &query);
            self.sky.root = v["place"].as_str().map(PathBuf::from);
            if self.vault_view.root.is_none() {
                self.vault_view.root = self.sky.root.clone();
            }
            self.sky.kept = (self.sky.pick.clone(), query, self.sky.root.clone());
        }
        let (demo, places) = (self.repos.demo.is_some(), self.sky_places());
        let place = self.sky_place(&places).cloned();
        if let Some(x) = place.as_ref().filter(|x| self.sky.root.as_ref() != Some(&x.root)) {
            self.sky.pick.folder.take_if(|_| self.sky.root.is_some());
            self.sky.root = Some(x.root.clone());
        }
        let (busy, failed, ready) = self.sky_load(ui, place.as_ref());
        let hidden = self.config.vault_hidden.clone();
        let query = ui.inputs[self.sky.input].text().trim().to_string();
        if query != self.sky.asked {
            (self.sky.asked, self.sky.at, self.sky.pos, self.sky.since) = (query.clone(), None, 0, ui.time);
            self.sky.enter &= !query.is_empty();
        }
        let (mut searching, mut lost, mut hits) = (busy && !query.is_empty(), None, None);
        if let Some(x) = place.as_ref().filter(|_| !query.is_empty() && ready) {
            let want = (x.clone(), query.clone());
            let found = {
                let mut hub = vault::lock(&self.vault);
                if hub.sky.asked.as_ref() != Some(&want) {
                    hub.sky.asked = None;
                }
                hub.sky.clone()
            };
            if found.asked.is_none() {
                vault::find(&self.vault, |h| &mut h.sky, x.clone(), crate::privacy::mask(), query.clone());
            }
            searching = found.shown.as_ref() != Some(&want) || found.busy;
            lost = found.failed.filter(|_| !searching);
            hits = Some(found.hits).filter(|_| found.shown.is_some_and(|s| s.0 == *x));
            ui.unsettled |= searching;
        }
        self.sky.sort(&hidden, hits.as_ref(), false);
        if let Some(x) = &place {
            for (_, path) in touched.iter().filter(|t| t.0 == x.root) {
                self.sky.flash(path, ui.time);
            }
            self.sky.watch(store, &x.root, ui.time);
        }
        self.sky_reading(ui.time);
        let covers: Vec<Rect> = self.panels.iter().map(|p| p.rect).chain(self.sessions.rect.filter(|_| self.sessions.open)).collect();
        let (cursor, pressed) = (ui.input.cursor, ui.input.pressed);
        if cursor.is_some_and(|c| covers.iter().any(|r| r.contains(c))) || !on {
            ui.input.cursor = None;
        }
        let cover = std::mem::replace(&mut ui.cover, covers);
        let (alpha, first) = (std::mem::replace(&mut ui.alpha, self.sky.t), ui.access.len());
        let mut action = None;
        self.sky.usable = ready || busy;
        self.sky.typing &= !self.sessions.searching();
        if self.sky.usable {
            self.sky_keys(ui, searching, busy);
        } else {
            self.sky.typing = false;
            self.sky.menu.take_if(|_| places.len() < 2);
        }
        self.sky.count = match (self.sky.narrow(), self.sky.order.len()) {
            _ if searching && ui.time - self.sky.since > WAIT => "Searching…".into(),
            _ if lost.is_some() => "Search failed".into(),
            (true, 0) if !searching => NO_MATCH.into(),
            (narrow, n) => {
                let all = self.sky.shown.iter().filter(|s| **s).count();
                if narrow { format!("{n} of {all}") } else { inspect::plural(all, "note") }
            }
        };
        let said = self.sky_said(place.as_ref(), demo, busy, failed, lost, &hidden);
        if let Some((text, button)) = said {
            if self.sky_message(ui, &text, button) {
                match button {
                    "Show every folder" => {
                        self.config.vault_hidden.retain(|h| !place.as_ref().is_some_and(|x| h.starts_with(&x.root)));
                        self.config.save();
                    }
                    SHOW_ALL => {
                        self.sky.pick = Pick::default();
                        ui.set_input(self.sky.input, "");
                    }
                    _ => action = Some(self.vault_again(place.as_ref())),
                }
            }
        }
        if !on {
            ui.access.truncate(first);
        }
        (ui.alpha, ui.cover, ui.input.cursor) = (alpha, cover, cursor);
        self.sky.typing &= !pressed || cursor.is_some_and(|c| self.sky.bar.contains(c));
        self.sky.aim(ui.dt, ui.time, ui.reduced, self.sky.pick.any() || hits.is_some());
        ui.unsettled |= self.sky.keep_at.is_some() || self.sky.refresh.is_some();
        self.sky_keep(ui, false);
        action
    }

    fn sky_load(&mut self, ui: &mut Ui, place: Option<&Place>) -> (bool, Option<String>, bool) {
        let Some(x) = place else {
            self.sky.adopt(Arc::default(), ui.time);
            return (false, None, false);
        };
        if self.sky.refresh.is_some_and(|t| ui.time >= t) {
            (self.sky.refresh, self.sky.stale) = (None, true);
        }
        let (asked, shown, busy, atlas, failed) = {
            let l = atlas::lock(&self.sky.load);
            (l.asked.clone(), l.shown.clone(), l.busy, l.atlas.clone(), l.failed.clone())
        };
        if !busy && shown.as_ref() == Some(x) {
            self.sky.adopt(atlas, ui.time);
        }
        if asked.as_ref() != Some(x) || (self.sky.stale && !busy) {
            if asked.as_ref() != Some(x) {
                self.sky.since = ui.time;
            }
            self.sky.stale = false;
            vault::lock(&self.vault).sky.asked = None;
            let file = crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("vault-places.json"));
            atlas::ask(&self.sky.load, &self.vault, x.clone(), crate::privacy::mask(), file);
            ui.unsettled = true;
        }
        let current = shown.as_ref() == Some(x);
        ui.unsettled |= busy || asked.as_ref() != Some(x);
        (!current, failed.filter(|_| current && !busy), current && !self.sky.atlas.nodes.is_empty())
    }

    fn sky_reading(&mut self, now: f32) {
        let file = self.panels.iter().rev().filter(|p| p.vault && !p.closing).find_map(|p| p.file.as_ref()).map(|f| f.path.clone());
        if file == self.sky.opened && (file.is_none() || self.sky.open.is_some()) {
            return;
        }
        let rel = file.as_ref().and_then(|f| relative(&self.sky.atlas.place.root, f));
        self.sky.open = rel.as_ref().and_then(|r| self.sky.by_path.get(&r.to_lowercase()).copied());
        if let Some(r) = rel.filter(|_| file != self.sky.opened) {
            self.sky.flash(&r, now);
        }
        self.sky.opened = file;
    }

    fn sky_keys(&mut self, ui: &mut Ui, searching: bool, busy: bool) {
        let palette = self.palette.as_ref().is_some_and(|m| !m.closing);
        if self.open || self.sessions.searching() || self.bar_menu().is_some() || palette || self.config.first_run {
            return;
        }
        if shortcut(ui, "Ctrl+F") {
            (self.sky.typing, self.focus) = (true, None);
        }
        if self.focus.is_some() {
            if !ui.input.keys.iter().any(|k| matches!(k, Key::Text(t) if !t.trim().is_empty() && !t.chars().any(char::is_control)) || *k == Key::Shortcut("Ctrl+V".into())) {
                return;
            }
            (self.sky.typing, self.focus) = (true, None);
        }
        if self.sky.typing && (ui.key(NamedKey::Tab) || ui.key(NamedKey::F6)) {
            self.sky.typing = false;
            return self.focus_bar();
        }
        let written = self.sky.typing && ui.input.keys.iter().any(|k| matches!(k, Key::Text(_)));
        if (busy || !self.sky.atlas.nodes.is_empty()) && ui.key(NamedKey::Enter) {
            self.sky.enter = true;
        }
        ui.unsettled |= written;
        if self.sky.enter && !searching && !written {
            self.sky.enter = false;
            self.sky_go(ui, 0);
        }
        let by = ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32;
        if by != 0 && !searching {
            self.sky_go(ui, by);
        }
        if (self.sky.typing || !self.sessions.open) && ui.key(NamedKey::Escape) {
            if self.sky.typing || !self.sky.asked.is_empty() {
                ui.set_input(self.sky.input, "");
                self.sky.typing = false;
            } else {
                self.sky.at = None;
                self.sky.fly = self.sky.home();
            }
        }
    }

    fn sky_places(&self) -> Vec<Place> {
        if self.repos.demo.is_some() { Vec::new() } else { self.config.notes_places() }
    }

    fn sky_segs(&self, ui: &mut Ui) -> Vec<Seg> {
        let (p, places, usable) = (&self.sky.pick, self.sky_places(), self.sky.usable && !self.sky.atlas.nodes.is_empty());
        let (size, pad, gap) = (ui.px(13.0), ui.px(S8), ui.px(S4));
        let place = self.sky_place(&places).filter(|_| places.len() > 1);
        let whole = place.map_or("All folders".to_string(), |x| crate::privacy::dir(&x.root).to_string());
        let whose = place.map_or(String::new(), |x| format!("Notes from {}. ", crate::privacy::place(&x.root)));
        let date = DATES.iter().find(|d| d.1 == p.days).map_or(DATES[0].0, |d| d.0);
        let show = if p.fresh { "New" } else if p.important { "Important" } else { "All notes" };
        let segs = [
            (Which::Folder, "sky-folder", p.folder.as_ref().map_or(whole, |f| folder_name(f).to_string()), p.folder.is_some(), format!("{whose}Show one folder, or hide some")),
            (Which::Tag, "sky-tag", p.tag.as_ref().map_or("Any tag".into(), |t| format!("#{t}")), p.tag.is_some(), "Show the notes with one tag".into()),
            (Which::Date, "sky-date", date.into(), p.days > 0, "Show the notes edited lately".into()),
            (Which::Show, "sky-show", show.into(), p.fresh || p.important, "Show every note, new ones or important ones".into()),
        ];
        let icon = ui.measure(FOLDER_ICON, size, Font::Icon) + pad;
        let widths = segs.each_ref().map(|s| ui.measure(&s.2, size, Font::Label));
        let room = ui.size.x - pad * 2.0 - self.sky_cell(ui) * 3.0 - gap * 8.0 - icon - pad * 8.0;
        let cap = shrink(widths[0], widths[1], widths.iter().sum::<f32>() - room).min(ui.px(200.0));
        segs.into_iter().map(|(which, key, label, on, tip)| {
            let text = if matches!(which, Which::Folder | Which::Tag) { ui.fit(&label, size, Font::Label, cap) } else { label.clone() };
            let live = usable || (which == Which::Folder && place.is_some());
            let tip = if !live { "There are no notes to filter yet".into() } else if text != label { format!("{label}\n{tip}") } else { tip };
            let w = ui.measure(&text, size, Font::Label) + pad * 2.0 + if which == Which::Folder { icon } else { 0.0 };
            Seg { which, key, label, text, on, live, tip, w }
        }).collect()
    }

    fn sky_cell(&self, ui: &mut Ui) -> f32 {
        ui.measure(GEAR, ui.px(13.0), Font::Icon) + ui.px(S8) * 2.0
    }

    fn vault_rect(&self, ui: &Ui, w: f32) -> Rect {
        let (h, edge) = (ui.px(ROW_HEAD), ui.px(S8));
        Rect::new(((self.span - w) * 0.5).min(ui.size.x - w - edge).max(edge).round(), ui.size.y - h - ui.px(S16), w, h)
    }

    pub(super) fn vault_pill(&self, ui: &mut Ui) -> Rect {
        let w = self.sky_segs(ui).iter().map(|s| s.w.round()).sum::<f32>() + self.sky_cell(ui) * 3.0 + ui.px(S4) * 8.0;
        self.vault_rect(ui, w)
    }

    pub(super) fn vault_bar(&mut self, ui: &mut Ui, away: f32, target: Option<&Agent>, tasks: usize) -> Option<Action> {
        let (size, pad, gap, cell, dt) = (ui.px(13.0), ui.px(S8), ui.px(S4), self.sky_cell(ui), ui.motion_dt());
        let segs = self.sky_segs(ui);
        let widths: Vec<f32> = segs.iter().zip(&mut self.sky.seg_w).map(|(s, g)| {
            if g.get() == 0.0 {
                *g = Glide::new(s.w);
            }
            g.toward(s.w, dt).round()
        }).collect();
        let pill = self.vault_rect(ui, widths.iter().sum::<f32>() + cell * 3.0 + gap * 8.0);
        let shape = self.vault_rect(ui, self.bar_total).toward(&pill, away);
        let typing = self.sky.typing && !self.open;
        let k = bezier(EASE, ui.transition("bar:search", typing, BASE));
        let field = self.vault_rect(ui, ui.px(640.0).min(ui.size.x - ui.px(S16)));
        let shape = shape.toward(&field, k);
        let shape = Rect::new(shape.x.round(), shape.y, shape.w.round(), shape.h);
        self.sky.bar = if typing { field } else { Rect::default() };
        ui.floor = pill.y;
        self.field = None;
        self.usage_open = false;
        for m in self.pick.iter_mut().map(|p| &mut p.2).chain(&mut self.speed).chain(&mut self.roles_menu) {
            m.closing = true;
        }
        ui.lens(shape, pill.h * 0.5, 1.0);
        if ui.flat > 0.0 {
            let [r, g, b] = super::super::TILE;
            ui.fill(shape, pill.h * 0.5, [r, g, b, ui.flat]);
            ui.outline(shape, pill.h * 0.5, veil(super::super::PILL_EDGE, ui.flat));
        }
        if !self.in_vault() {
            ui.input.cursor = None;
        }
        let (alpha, cursor, first) = (ui.alpha * (away * 2.0 - 1.0), ui.input.cursor, ui.access.len());
        ui.alpha = alpha * (1.0 - k) * (1.0 - k);
        if typing || k > 0.5 {
            ui.input.cursor = None;
        }
        let mut spot = Rect::new(pill.x + gap, pill.y + gap, cell, pill.h - gap * 2.0);
        let round = spot.h * 0.5;
        let gear_clicked = self.gear_button(ui, spot);
        let mut stops = vec![("settings".to_string(), spot)];
        spot.x += cell + gap;
        let mut flip = None;
        for (s, w) in segs.iter().zip(widths) {
            let seg = Rect { w, ..spot };
            let mut open = false;
            if let Some(m) = self.sky.menu.as_mut().filter(|m| s.which.owns(m.0)) {
                (m.1, open) = (seg, !m.2.closing);
            }
            if s.live && ui.round_button(seg, round) {
                flip = Some(s.key);
            }
            if !open {
                ui.hint(seg, &s.tip);
            }
            let name = match s.which { Which::Show => "Notes".into(), w => format!("{w:?}") };
            ui.describe(s.key, Role::Button, format!("{name}: {}. {}", s.label, s.tip), seg);
            let faded = ui.alpha;
            ui.alpha *= if s.live { 1.0 } else { 0.45 };
            let mut x = seg.x + pad;
            if s.which == Which::Folder {
                ui.text_in(FOLDER_ICON, Rect { x, ..seg }, size, DIM, Font::Icon, None);
                x += ui.measure(FOLDER_ICON, size, Font::Icon) + pad;
            }
            ui.text_in(&s.text, Rect { x, ..seg }, size, if s.on || open { TEXT } else { DIM }, Font::Label, Some(Rect { w: seg.w - pad * 0.5, ..seg }));
            ui.alpha = faded;
            stops.push((s.key.into(), seg));
            spot.x += w + gap;
        }
        let rolled = ui.count_n("bar:tasks", tasks);
        let more_clicked = self.more_button(ui, spot, tasks, rolled);
        self.bar_at = (Rect::default(), Rect::default(), spot, rolled);
        stops.push(("more".into(), spot));
        spot.x += cell + gap;
        let (kept, usable) = (!self.sky.asked.is_empty(), self.sky.usable);
        let find_clicked = usable && ui.round_button(spot, round);
        let faded = ui.alpha;
        ui.alpha *= if usable { 1.0 } else { 0.45 };
        ui.press_icon("bar:find", spot, FIND, size, if kept { TEXT } else { DIM });
        if kept {
            ui.text(DOT, Vec2::new(spot.x + spot.w - ui.px(13.0), spot.y + ui.px(5.0)), ui.px(7.0), super::super::AMBER, Font::Icon, None);
        }
        ui.alpha = faded;
        let tip = match (usable, kept) {
            (false, _) => "There are no notes to search yet".to_string(),
            (_, true) => format!("Searching for “{}”: {}. Click to change it", inspect::short(&self.sky.asked, 40), self.sky.count),
            _ if self.sky.narrow() => format!("Search your notes: click, or just start typing (Ctrl+F). Showing {}", self.sky.count),
            _ => "Search your notes: click, or just start typing (Ctrl+F)".into(),
        };
        ui.hint(spot, &tip);
        ui.describe("find-notes", Role::Button, tip, spot);
        stops.push(("find-notes".into(), spot));
        let rects: Vec<Rect> = stops[1..=segs.len()].iter().map(|s| s.1).collect();
        if flip.is_some() || gear_clicked || more_clicked {
            self.focus = None;
        }
        let keyed = self.bar_keys(ui, stops, target);
        let keyed = keyed.as_deref();
        if let Some((s, seg)) = segs.iter().zip(rects).find(|(s, _)| s.live && flip.or(keyed) == Some(s.key)) {
            match self.sky.menu.as_mut().filter(|m| s.which.owns(m.0) && !m.2.closing) {
                Some(m) => m.2.closing = true,
                None => self.sky.menu = Some((s.which, seg, Menu { sel: usize::MAX, rows: 12, ..Menu::default() })),
            }
        }
        if find_clicked || (usable && keyed == Some("find-notes")) {
            if self.open {
                self.dismiss();
                self.open = false;
            }
            (self.sky.typing, self.focus) = (true, None);
        }
        if gear_clicked || keyed == Some("settings") {
            self.toggle_settings(ui);
        }
        if more_clicked || keyed == Some("more") {
            self.more_flip();
        }
        if typing || k > 0.5 {
            ui.access.truncate(first);
        }
        (ui.alpha, ui.input.cursor) = (alpha * (k * 2.0 - 1.0).max(0.0), cursor);
        if typing || k > 0.5 {
            self.sky_field(ui, field, typing);
        }
        None
    }

    fn sky_field(&mut self, ui: &mut Ui, field: Rect, typing: bool) {
        let (size, small, pad) = (ui.px(14.0), ui.px(12.0), ui.px(S16));
        let input = self.sky.input;
        ui.text_in(FIND, Rect { x: field.x + pad, ..field }, small, DIM, Font::Icon, None);
        let x = field.x + pad + ui.measure(FIND, small, Font::Icon) + ui.px(S8);
        let clear = Rect::new(field.x + field.w - field.h + ui.px(S4), field.y + ui.px(S4), field.h - ui.px(S8), field.h - ui.px(S8));
        let written = !ui.inputs[input].text().is_empty();
        let end = if written { clear.x - ui.px(S8) } else { field.x + field.w - pad };
        let w = ui.measure(&self.sky.count, small, Font::Text);
        let side = Rect::new(end - w, field.y, w, field.h);
        ui.text_in(&self.sky.count, side, small, DIM, Font::Text, None);
        ui.describe("sky-count", Role::Label, self.sky.count.clone(), side);
        if self.sky.atlas.left > 0 {
            ui.hint(side, &format!("{} too large or not plain text, so left out", inspect::plural(self.sky.atlas.left, "note")));
        }
        if written {
            if ui.round_button(clear, clear.h * 0.5) {
                ui.set_input(input, "");
            }
            ui.press_icon("bar:clear", clear, CROSS, small, DIM);
            ui.hint(clear, "Clear the search");
            ui.describe("sky-clear", Role::Button, "Clear the search", clear);
        }
        let line = (size * LINE).round();
        let text = Rect::new(x, field.y + ((field.h - line) * 0.5).round(), side.x - ui.px(S12) - x, line);
        if typing && self.focus.is_none() && self.bar_menu().is_none() {
            ui.input_field(input, text, size);
        } else {
            ui.input_text(input, text, size);
        }
        let query = ui.inputs[input].text();
        if query.is_empty() {
            ui.text_in(GHOST, Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(text));
            ui.hint(text, "Enter flies to the best match, and Enter again opens it");
        }
        let n = ui.access.len();
        ui.describe("sky-search", Role::SearchInput, format!("{GHOST}, Ctrl+F"), Rect { w: side.x - field.x, ..field });
        ui.access[n].value = Some(query);
    }

    fn sky_place<'a>(&self, places: &'a [Place]) -> Option<&'a Place> {
        places.iter().find(|x| Some(&x.root) == self.vault_view.root.as_ref()).or(places.first())
    }

    pub(super) fn sky_menu(&mut self, ui: &mut Ui) {
        let Some((mut which, anchor, mut menu)) = self.sky.menu.take() else { return };
        let places = self.sky_places();
        let Some(root) = self.sky_place(&places).map(|x| x.root.clone()) else { return };
        let a = if self.sky.atlas.place.root == root { self.sky.atlas.clone() } else { Arc::default() };
        let mark = |on: bool| if on { format!(" {CHECK}") } else { String::new() };
        let all = if matches!(which, Which::Folder | Which::Hide) { folders(&a) } else { Vec::new() };
        let count = |n: usize| inspect::plural(n, "note");
        let p = &self.sky.pick;
        let mut rows: Vec<(String, Row)> = Vec::new();
        match which {
            Which::Folder => {
                if places.len() > 1 {
                    rows.push((format!("{HEAD}Notes from"), Row::Still));
                    rows.extend(places.iter().map(|x| (format!("{}{}\t{}", crate::privacy::dir(&x.root), mark(x.root == root), crate::privacy::place(&x.root)), Row::Place(x.root.clone()))));
                }
                if !all.is_empty() {
                    if places.len() > 1 {
                        rows.push((RULE.into(), Row::Still));
                    }
                    let off = all.iter().filter(|f| hides(&self.config.vault_hidden, &root, &f.0)).count();
                    rows.push((format!("Every folder{}\t{}", mark(p.folder.is_none()), count(a.nodes.len())), Row::Folder(None)));
                    rows.push((format!("Hide folders…{}", if off > 0 { format!("\t{off} hidden") } else { String::new() }), Row::Hiding));
                    rows.push((RULE.into(), Row::Still));
                    rows.extend(all.iter().map(|(f, n)| (format!("{}{}\t{}", folder_name(f), mark(p.folder.as_ref() == Some(f)), count(*n)), Row::Folder(Some(f.clone())))));
                }
            }
            Which::Tag if a.tags.is_empty() && p.tag.is_none() => {
                menu.locked = vec![0];
                rows.push(("No tags in these notes".into(), Row::Still));
            }
            Which::Tag => {
                rows.push((format!("Any tag{}", mark(p.tag.is_none())), Row::Tag(None)));
                rows.extend(a.tags.iter().take(300).map(|(t, n)| (format!("#{t}{}\t{}", mark(p.tag.as_ref() == Some(t)), count(*n)), Row::Tag(Some(t.clone())))));
            }
            Which::Date => rows.extend(DATES.iter().map(|d| (format!("{}{}", d.0, mark(p.days == d.1)), Row::Days(d.1)))),
            Which::Show => rows.extend([
                (format!("All notes{}", mark(!p.fresh && !p.important)), Row::Show(false, false)),
                (format!("New{}\tLast {NEW_DAYS} days, in orange", mark(p.fresh)), Row::Show(true, false)),
                (format!("Important{}\tPinned or often linked", mark(p.important)), Row::Show(false, true)),
            ]),
            Which::Hide => {
                rows.push((format!("{SEEN} Show every folder"), Row::Hide(None)));
                rows.extend(all.iter().map(|(f, n)| {
                    let off = hides(&self.config.vault_hidden, &root, f);
                    (format!("{} {}\t{}{}", if off { UNSEEN } else { SEEN }, folder_name(f), count(*n), if off { ", hidden" } else { "" }), Row::Hide(Some(f.clone())))
                }));
            }
        }
        if rows.is_empty() {
            return;
        }
        if menu.sel == usize::MAX {
            menu.sel = rows.iter().position(|r| r.0.contains(CHECK) && !matches!(r.1, Row::Place(_))).unwrap_or(0);
        }
        let (items, picks): (Vec<String>, Vec<Row>) = rows.into_iter().unzip();
        let picked = ui.menu(&mut menu, anchor, true, ui.px(200.0), &items).map(|k| picks[k].clone());
        let stays = matches!(picked, Some(Row::Hiding | Row::Hide(_)));
        menu.closing |= (picked.is_some() && !stays) || self.open || !self.in_vault() || ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor);
        let p = &mut self.sky.pick;
        match picked {
            Some(Row::Place(to)) => self.vault_view.root = Some(to),
            Some(Row::Folder(to)) => {
                let balls = a.groups.iter().filter(|g| g.notes > 0 && to.as_ref().is_none_or(|f| under(&g.name, f))).map(|g| (g.pos, g.radius));
                self.sky.fly = Some(balls.collect());
                p.folder = to;
            }
            Some(Row::Tag(to)) => p.tag = to,
            Some(Row::Days(to)) => p.days = to,
            Some(Row::Show(fresh, important)) => (p.fresh, p.important) = (fresh, important),
            Some(Row::Hiding) => (which, menu.sel) = (Which::Hide, 0),
            Some(Row::Hide(to)) => {
                match to {
                    Some(f) => toggle_hidden(&mut self.config.vault_hidden, &root, &f, &all),
                    None => self.config.vault_hidden.retain(|h| !h.starts_with(&root)),
                }
                self.config.save();
            }
            Some(Row::Still) | None => {}
        }
        if !menu.done() {
            self.sky.menu = Some((which, anchor, menu));
        }
    }

    fn sky_said(&self, place: Option<&Place>, demo: bool, busy: bool, failed: Option<String>, lost: Option<String>, hidden: &[PathBuf]) -> Option<(String, &'static str)> {
        let a = &self.sky.atlas;
        if demo {
            return Some((DEMO.into(), ""));
        }
        let Some(x) = place else { return Some((NO_FOLDER.into(), "Choose a folder")) };
        if let Some(e) = failed.or(lost) {
            return Some((e, "Choose again"));
        }
        if busy {
            return Some((String::new(), ""));
        }
        if a.nodes.is_empty() {
            let text = if a.left > 0 { format!("None of the {} here could be read: they are too large or not plain text", inspect::plural(a.left, "note")) } else { "This folder has no Markdown files yet. Notes you or your agents save here show up as stars".into() };
            return Some((text, "Choose another folder"));
        }
        let all = !hidden.is_empty() && a.groups.iter().filter(|g| g.notes > 0).all(|g| hides(hidden, &x.root, &g.name));
        if all {
            return Some(("Every folder is hidden, so there are no stars to show".into(), "Show every folder"));
        }
        (self.sky.count == NO_MATCH && !self.sky.typing).then(|| ("No note matches your search and filters".into(), SHOW_ALL))
    }

    fn sky_message(&mut self, ui: &mut Ui, text: &str, button: &str) -> bool {
        let (size, small, pad, row) = (ui.px(13.0), ui.px(12.0), ui.px(S16), ui.px(ROW));
        if text.is_empty() {
            if ui.time - self.sky.since > WAIT {
                let said = "Reading your notes…";
                let w = ui.measure(said, size, Font::Text) + ui.px(S24);
                let at = Rect::new(((ui.size.x - w) * 0.5).round(), (ui.size.y * 0.45).round(), w + ui.px(S8), row);
                ui.loading(said, at, size, DIM, None);
                ui.describe("sky-loading", Role::Label, said, at);
                ui.breathing = true;
            }
            return false;
        }
        let w = ui.px(420.0).min(ui.size.x - pad * 2.0);
        let h = ui.wrapped_height(text, size, w - pad * 2.0);
        let foot = if button.is_empty() { 0.0 } else { row + ui.px(S8) };
        let card = Rect::new(((ui.size.x - w) * 0.5).round(), ((ui.size.y - h - foot - pad * 2.0) * 0.45).round(), w, h + foot + pad * 2.0);
        ui.panel(card, ui.px(ROUND_CARD), self.sky.t);
        ui.wrapped(text, Vec2::new(card.x + pad, card.y + pad), size, TEXT, Font::Text, w - pad * 2.0, Some(card));
        ui.describe("sky-message", Role::Label, text, Rect::new(card.x + pad, card.y + pad, w - pad * 2.0, h));
        if button.is_empty() {
            return false;
        }
        let at = Rect::new(card.x + pad, card.y + pad + h + ui.px(S8), w - pad * 2.0, row);
        let wide = ui.measure(button, small, Font::Text) + ui.px(S16);
        let c = word_chip(ui, button, at.x + wide, at, card);
        ui.describe("sky-choose", Role::Button, button, c);
        ui.clicked(c) || (!self.open && !self.sky.typing && self.bar_menu().is_none() && self.focus.is_none() && self.sky.atlas.nodes.is_empty() && ui.key(NamedKey::Enter))
    }

    pub(super) fn sky_names(&mut self, ui: &mut Ui) {
        if self.sky.t <= 0.0 || self.sky.galaxy.dots.is_empty() {
            return self.sky.spots.clear();
        }
        let (size, scale) = (ui.size, ui.scale);
        let over = ui.input.cursor.filter(|c| !ui.input.down && !ui.over_ui(*c) && !self.blocks_hover() && self.in_vault());
        self.sky.hover = over.and_then(|c| self.sky.star_at(c, size, scale));
        self.sky.spots.clear();
        let s = &self.sky;
        let a = s.atlas.clone();
        let narrow = s.pick.any() || !s.asked.is_empty();
        let special = |i: usize| s.hover == Some(i) || s.at == Some(i) || s.open == Some(i);
        let focal = size.y * FOCAL / scale;
        let mut near: Vec<(u8, f32, usize, f32)> = Vec::new();
        for (i, n) in a.nodes.iter().enumerate().filter(|(i, _)| s.shown[*i]) {
            let Some((at, depth)) = s.project(n.pos, size) else { continue };
            if at.x < 0.0 || at.y < 0.0 || at.x > size.x || at.y > size.y {
                continue;
            }
            let k = if special(i) { 1.0 } else if narrow && !s.lit[i] { 0.0 } else { step(55.0, 105.0, atlas::SPACE * focal / depth) };
            if k > 0.0 {
                let rank = if s.hover == Some(i) { 0 } else if special(i) { 1 } else if s.names.contains_key(&i) { 2 } else { 3 };
                near.push((rank, depth / (0.6 + n.weight()), i, k));
            }
        }
        near.sort_unstable_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
        near.truncate(MOST_NAMES * 3);
        let mut taken = Taken::around(ui, (ui.px(12.0) * LINE).round().max(1.0));
        let air = ui.px(S4);
        let mut placed: Vec<(usize, String, Rect, f32)> = Vec::new();
        for (_, _, i, k) in near {
            if placed.len() >= MOST_NAMES {
                break;
            }
            let Some((name, r)) = self.sky_name_rect(ui, i) else { continue };
            if !taken.hits(&r) {
                taken.add(Rect::new(r.x - air, r.y, r.w + air * 2.0, r.h));
                placed.push((i, name, r, k));
            }
        }
        let (dt, fast) = (ui.motion_dt() / FAST, ui.alpha);
        let mut names: HashMap<usize, f32> = HashMap::new();
        for (i, name, r, k) in &placed {
            let t = (self.sky.names.get(i).copied().unwrap_or(0.0) + dt).min(1.0);
            ui.unsettled |= t < 1.0;
            names.insert(*i, t);
            self.sky_name(ui, *i, name, *r, k * t * self.sky.t);
            if k * t > 0.3 {
                let whole = a.nodes[*i].path.as_str();
                ui.describe(format!("sky:{whole}"), Role::Button, format!("Open {}", title(whole).0), *r);
                self.sky.spots.push((*r, *i));
            }
        }
        for (i, was) in std::mem::take(&mut self.sky.names) {
            let t = was - dt;
            if t <= 0.0 || names.contains_key(&i) || !self.sky.shown[i] {
                continue;
            }
            if let Some((name, r)) = self.sky_name_rect(ui, i).filter(|x| !taken.hits(&x.1)) {
                taken.add(r);
                names.insert(i, t);
                ui.unsettled = true;
                self.sky_name(ui, i, &name, r, t * self.sky.t);
            }
        }
        self.sky.names = names;
        if let Some((p, depth)) = self.sky.at.and_then(|i| self.sky.project(a.nodes[i].pos, size)) {
            let r = self.sky.star_px(self.sky.at.unwrap_or(0), depth, size, scale) * 1.6 + ui.px(S4);
            let ring = Rect::new(p.x - r, p.y - r, r * 2.0, r * 2.0);
            if !ui.hits.iter().any(|h| h.overlaps(&ring)) {
                ui.ring(ring, r);
            }
        }
        let mut order: Vec<usize> = (0..a.groups.len()).filter(|k| self.sky.groups_lit[*k]).collect();
        order.sort_unstable_by_key(|k| std::cmp::Reverse(a.groups[*k].notes));
        for g in order.into_iter().map(|k| &a.groups[k]) {
            let Some((p, depth)) = self.sky.project(g.pos, size) else { continue };
            let k = (1.0 - step(40.0, 80.0, atlas::SPACE * focal / depth)) * self.sky.t;
            let y = p.y - g.radius * focal * scale / depth;
            if k <= 0.02 || p.x < 0.0 || p.x > size.x || y < 0.0 || y > size.y {
                continue;
            }
            let small = ui.px(12.0);
            let name = &ui.fit(folder_name(&g.name), small, Font::Title, ui.px(240.0));
            let (w, h) = (ui.measure(name, small, Font::Title), (small * LINE).round());
            let r = Rect::new((p.x - w * 0.5).clamp(air, (ui.size.x - w - air).max(air)).round(), (y - h).round(), w, h);
            if !taken.hits(&r) {
                taken.add(Rect::new(r.x - air * 2.0, r.y - air, r.w + air * 4.0, r.h + air * 2.0));
                inspect::halo(ui, name, Vec2::new(r.x, r.y), small, k, Font::Title, true);
                ui.text(name, Vec2::new(r.x, r.y), small, [DIM[0], DIM[1], DIM[2], (DIM[3] as f32 * k) as u8], Font::Title, None);
                ui.describe(format!("sky-group:{}", g.name), Role::Label, format!("{name}, {}", inspect::plural(g.notes, "note")), r);
            }
        }
        ui.alpha = fast;
    }

    fn sky_name_rect(&self, ui: &mut Ui, i: usize) -> Option<(String, Rect)> {
        let n = self.sky.atlas.nodes.get(i)?;
        let (p, depth) = self.sky.project(n.pos, ui.size)?;
        let whole = self.sky.hover == Some(i) || self.sky.at == Some(i);
        let size = ui.px(12.0);
        let name = if whole { ui.fit(n.name(), size, Font::Text, ui.size.x * 0.6) } else { inspect::short(n.name(), 32) };
        let (w, h) = (ui.measure(&name, size, Font::Text), (size * LINE).round());
        let up = self.sky.star_px(i, depth, ui.size, ui.scale) * 1.5 + ui.px(S4);
        let x = (p.x - w * 0.5).clamp(ui.px(S4), (ui.size.x - w - ui.px(S4)).max(ui.px(S4)));
        Some((name, Rect::new(x, p.y - up - h, w, h)))
    }

    fn sky_name(&self, ui: &mut Ui, i: usize, name: &str, r: Rect, k: f32) {
        let size = ui.px(12.0);
        let bright = self.sky.hover == Some(i) || self.sky.at == Some(i) || self.sky.open == Some(i);
        let tone = if bright { TEXT } else { DIM };
        inspect::halo(ui, name, Vec2::new(r.x, r.y), size, k, Font::Text, true);
        ui.text(name, Vec2::new(r.x, r.y), size, [tone[0], tone[1], tone[2], (tone[3] as f32 * k) as u8], Font::Text, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::camera::Camera;

    fn draw(ui: &mut Ui, shell: &mut Shell, cam: &mut Camera, keys: Vec<Key>, at: Option<Vec2>) -> Option<Action> {
        let size = Vec2::new(1280.0, 800.0);
        (cam.range, cam.reach) = (shell.sky.range, shell.sky.reach);
        if let Some(balls) = shell.sky.fly.take() {
            let (to, dist) = shell.sky.framed(&balls, cam.view(), size);
            cam.look(to, dist, true);
        }
        ui.begin(size, 1.0, 0.016);
        ui.input.keys = keys;
        (ui.input.cursor, ui.input.pressed) = (at, at.is_some());
        shell.sky.lens = cam.view_proj(size.x / size.y);
        let did = shell.build(ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
        did
    }

    fn has(ui: &Ui, key: &str) -> Option<Vec2> {
        ui.access.iter().find(|a| a.key == key).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5))
    }

    fn said(ui: &Ui, key: &str) -> String {
        ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default()
    }

    fn until(ui: &mut Ui, shell: &mut Shell, cam: &mut Camera, what: &str, done: impl Fn(&Ui, &Shell) -> bool) {
        for _ in 0..800 {
            draw(ui, shell, cam, Vec::new(), None);
            if done(ui, shell) {
                return;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        panic!("{what}: {:?}", ui.access.iter().map(|a| (&a.key, &a.label)).take(60).collect::<Vec<_>>());
    }

    fn typed(text: &str) -> Vec<Key> {
        text.chars().map(|c| Key::Text(c.to_string())).collect()
    }

    fn vault(name: &str, notes: &[(&str, &str)]) -> (PathBuf, Ui, Shell, Camera) {
        let base = std::env::temp_dir().join(format!("nova-sky-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        for (path, text) in notes {
            let file = path.split('/').fold(base.clone(), |d, n| d.join(n));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let mut ui = Ui::new();
        let shell = Shell::new(&mut ui, Config { layout: "vault".into(), notes_folder: Some(base.clone()), ..Config::default() });
        (base, ui, shell, Camera::new())
    }

    const NOTES: [(&str, &str); 6] = [
        ("work/release.md", "---\ntags: [ship]\npinned: true\n---\n# Release\nThe installer needs a certificate\n"),
        ("work/login.md", "Tokens last an hour, see [[release]]\n"),
        ("work/deep/plan.md", "The plan links to [[login]]\n"),
        ("home/garden.md", "Tomatoes and basil #plants\n"),
        ("home/kitchen.md", "Basil again #plants\n"),
        ("me.md", "About me\n"),
    ];

    #[test]
    fn notes_are_searched_flown_to_and_opened_with_the_keyboard() {
        let (base, mut ui, mut shell, mut cam) = vault("keys", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |_, s| s.sky.galaxy.dots.len() == 6);
        assert!(has(ui, "sky-search").is_none() && shell.sky.bar == Rect::default(), "nothing is typed, so the bar keeps its buttons");
        assert!(!shell.wants_keys() && !shell.covers_scene());
        shell.sky.typing = true;
        assert!(shell.wants_keys() && !shell.holds_clicks(), "typing a search leaves the stars clickable");
        draw(ui, shell, cam, typed("certificate"), None);
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Enter)], None);
        until(ui, shell, cam, "one match", |_, s| s.sky.count == "1 of 6" && s.sky.at.is_some());
        let at = shell.sky.at.unwrap();
        assert_eq!(shell.sky.atlas.nodes[at].path, "work/release.md");
        assert!(shell.panels.is_empty(), "the first Enter only flies there");
        (0..200).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        let glow = |s: &Shell, path: &str| s.sky.galaxy.dots[s.sky.by_path[path]].glow;
        assert!(glow(shell, "work/release.md") > 10.0 * glow(shell, "home/garden.md"), "a match lights up and the rest dims");
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Enter)], None);
        assert_eq!(shell.top().file.as_ref().map(|f| f.path.clone()), Some(base.join("work").join("release.md")));
        until(ui, shell, cam, "the open note stays bright", |_, s| s.sky.open == Some(at));
        assert_eq!(shell.sky.blinks.len(), 1);
        shell.panels.last_mut().unwrap().closing = true;
        shell.open = false;
        (0..60).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Escape)], None);
        until(ui, shell, cam, "Esc brings every note back and the buttons with them", |ui, s| s.sky.order.len() == 6 && has(ui, "sky-search").is_none() && has(ui, "sky-folder").is_some());
        assert!(!shell.wants_keys());
        (0..400).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert!(shell.sky.galaxy.resting() && !shell.sky.animating() && !ui.unsettled && !ui.breathing, "nothing moves once it rests");
        let stamp = shell.sky.galaxy.stamp;
        (0..50).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert_eq!(shell.sky.galaxy.stamp, stamp);
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn filters_and_hidden_folders_narrow_the_stars_and_are_remembered() {
        let (base, mut ui, mut shell, mut cam) = vault("filters", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |_, s| s.sky.count == "6 notes");
        (0..60).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        let pick = |ui: &mut Ui, shell: &mut Shell, cam: &mut Camera, chip: &str, row: &str| {
            let at = has(ui, chip).unwrap();
            draw(ui, shell, cam, Vec::new(), Some(at));
            (0..40).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
            let at = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.key.ends_with(row)).map(|a| Vec2::new(a.rect.x + 20.0, a.rect.y + a.rect.h * 0.5)).unwrap_or_else(|| panic!("no {row}"));
            draw(ui, shell, cam, Vec::new(), Some(at));
            (0..40).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        };
        pick(ui, shell, cam, "sky-folder", ":work");
        assert_eq!(shell.sky.count, "3 of 6");
        pick(ui, shell, cam, "sky-folder", ":Every folder");
        pick(ui, shell, cam, "sky-tag", ":#plants");
        assert_eq!(shell.sky.count, "2 of 6");
        pick(ui, shell, cam, "sky-tag", ":Any tag");
        pick(ui, shell, cam, "sky-show", ":Important");
        assert_eq!(shell.sky.count, "1 of 6");
        let back = Pick::read(&serde_json::from_str(&shell.sky.pick.json().to_string()).unwrap());
        assert!(back == shell.sky.pick && back.important);
        until(ui, shell, cam, "the filter is kept", |_, s| s.sessions.vault_view()["important"] == true);
        shell.sky.pick = Pick::default();
        pick(ui, shell, cam, "sky-folder", ":Hide folders…");
        let row = |ui: &Ui, name: &str| ui.access.iter().find(|a| a.key.starts_with("menu:") && a.key.ends_with(name)).map(|a| Vec2::new(a.rect.x + 20.0, a.rect.y + a.rect.h * 0.5)).unwrap();
        let at = row(ui, ":home");
        draw(ui, shell, cam, Vec::new(), Some(at));
        assert_eq!(shell.config.vault_hidden, [base.join("home")]);
        assert!(shell.sky.open_menu().is_some_and(|m| !m.closing), "the list stays open to hide more");
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Escape)], None);
        (0..40).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert_eq!(shell.sky.count, "4 notes");
        shell.sky.pick.days = 1;
        shell.sky.pick.tag = Some("gone".into());
        (0..3).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert_eq!((said(ui, "sky-message").as_str(), said(ui, "sky-choose").as_str()), ("No note matches your search and filters", SHOW_ALL));
        let at = has(ui, "sky-choose").unwrap();
        draw(ui, shell, cam, Vec::new(), Some(at));
        assert_eq!(shell.sky.pick, Pick::default());
        shell.config.vault_hidden = vec![base.join("home"), base.join("work"), base.clone()];
        draw(ui, shell, cam, Vec::new(), None);
        assert!(said(ui, "sky-message").contains("hidden") && has(ui, "sky-choose").is_some());
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_vault_bar_has_filters_in_place_of_agent_settings_and_its_search_opens_like_the_pencil() {
        let (base, mut ui, mut shell, mut cam) = vault("bar", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |ui, s| s.sky.count == "6 notes" && has(ui, "find-notes").is_some());
        (0..60).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert_eq!(shell.bar_stops, ["settings", "sky-folder", "sky-tag", "sky-date", "sky-show", "more", "find-notes"]);
        assert!(["bar:0", "bar:1", "speed", "role", "usage:rings", "compose"].iter().all(|k| has(ui, k).is_none()), "nothing here starts an agent");
        let at = has(ui, "find-notes").unwrap();
        draw(ui, shell, cam, Vec::new(), Some(at));
        draw(ui, shell, cam, typed("basil"), None);
        assert_eq!(ui.inputs[shell.sky.input].text(), "basil", "keys typed while it opens are kept");
        until(ui, shell, cam, "the bar becomes the search", |ui, s| has(ui, "sky-search").is_some() && has(ui, "sky-folder").is_none() && s.sky.count == "2 of 6");
        draw(ui, shell, cam, Vec::new(), Some(Vec2::new(40.0, 400.0)));
        until(ui, shell, cam, "a click elsewhere keeps the words", |ui, s| has(ui, "sky-search").is_none() && s.sky.count == "2 of 6");
        assert!(said(ui, "find-notes").contains("basil"));
        draw(ui, shell, cam, vec![Key::Shortcut("Ctrl+F".into())], None);
        until(ui, shell, cam, "Ctrl+F opens it again", |ui, _| has(ui, "sky-search").is_some());
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Tab)], None);
        assert!(!shell.sky.typing && shell.focus_key().as_deref() == Some("sky-folder"), "Tab goes on to the filters");
        until(ui, shell, cam, "the buttons are back", |ui, _| has(ui, "sky-folder").is_some());
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Enter)], None);
        (0..30).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        draw(ui, shell, cam, vec![Key::Named(NamedKey::ArrowUp)], None);
        draw(ui, shell, cam, vec![Key::Named(NamedKey::Enter)], None);
        assert_eq!(shell.sky.pick.folder.as_deref(), Some("work/deep"), "the keys work in the menu");
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn typing_goes_to_one_place_and_agent_settings_stay_as_they_are() {
        let (base, mut ui, mut shell, mut cam) = vault("keys-to", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |_, s| s.sky.count == "6 notes");
        shell.focus_bar();
        (0..3).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        draw(ui, shell, cam, typed("ba"), None);
        draw(ui, shell, cam, typed("sil"), None);
        assert!(shell.sky.typing && shell.focus.is_none(), "typing from the bar's buttons starts a search");
        assert_eq!(ui.inputs[shell.sky.input].text(), "basil");
        shell.sessions.toggle(ui);
        (0..3).for_each(|_| _ = draw(ui, shell, cam, typed("x"), None));
        assert!(!shell.sky.typing && ui.inputs[shell.sky.input].text() == "basil", "the session list takes the keys");
        shell.sessions.toggle(ui);
        let before = (shell.config.model.clone(), shell.config.effort.clone(), shell.config.mode.clone());
        for key in ["model", "effort", "mode"] {
            let key = Key::Shortcut(shell.config.key(key).into());
            draw(ui, shell, cam, vec![key], None);
        }
        assert_eq!(before, (shell.config.model.clone(), shell.config.effort.clone(), shell.config.mode.clone()));
        shell.sky_open(ui, 0);
        draw(ui, shell, cam, vec![Key::Shortcut(shell.config.key("model").into())], None);
        assert!(shell.open && before.0 == shell.config.model, "a note is not a chat");
        shell.focus_on(ui, "", Panel::default());
        draw(ui, shell, cam, vec![Key::Shortcut(shell.config.key("model").into())], None);
        assert_ne!(before.0, shell.config.model, "a new chat can still change its model");
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_chosen_notes_folder_is_there_again_after_a_restart() {
        let (base, mut ui, mut shell, mut cam) = vault("again", &NOTES);
        let (work, home) = (base.join("work"), base.join("home"));
        let place = |s: &mut Shell| {
            s.config.notes_folder = Some(home.clone());
            s.config.projects.push(crate::config::Project { folder: base.clone(), notes: Some(work.clone()), ..Default::default() });
        };
        place(&mut shell);
        until(&mut ui, &mut shell, &mut cam, "the first place", |_, s| s.sky.count == "2 notes");
        shell.vault_view.root = Some(work.clone());
        until(&mut ui, &mut shell, &mut cam, "the other place", |_, s| s.sky.count == "3 notes");
        shell.sky.pick.folder = Some("deep".into());
        until(&mut ui, &mut shell, &mut cam, "the other place, one folder", |_, s| s.sky.count == "1 of 3" && s.sessions.vault_view()["folder"] == "deep");
        let kept = shell.sessions.vault_view();
        let mut ui = Ui::new();
        let mut again = Shell::new(&mut ui, Config { layout: "vault".into(), ..Config::default() });
        place(&mut again);
        again.sessions.keep_vault(kept.clone());
        until(&mut ui, &mut again, &mut cam, "both are back", |_, s| s.sky.count == "1 of 3");
        again.vault_view.root = Some(home.clone());
        until(&mut ui, &mut again, &mut cam, "another place picked in the Notes tab drops the folder", |_, s| s.sky.count == "2 notes");
        let mut ui = Ui::new();
        let mut gone = Shell::new(&mut ui, Config { layout: "vault".into(), notes_folder: Some(home.clone()), ..Config::default() });
        gone.sessions.keep_vault(kept);
        until(&mut ui, &mut gone, &mut cam, "a place that was removed takes its folder filter with it", |_, s| s.sky.count == "2 notes");
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_missing_an_empty_and_an_unreadable_folder_each_say_so() {
        let (base, mut ui, mut shell, mut cam) = vault("none", &[]);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "an empty folder", |ui, _| said(ui, "sky-message").contains("no Markdown files"));
        std::fs::write(base.join("bad.md"), [0u8, 159, 146, 150, 0]).unwrap();
        shell.sky.stale = true;
        until(ui, shell, cam, "unreadable notes", |ui, _| said(ui, "sky-message").contains("could be read"));
        _ = std::fs::remove_dir_all(&base);
        shell.sky.stale = true;
        until(ui, shell, cam, "a folder that is gone", |ui, _| said(ui, "sky-choose") == "Choose again");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("a.md"), "back").unwrap();
        shell.config.layout = "orbit".into();
        (0..200).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        shell.config.layout = "vault".into();
        until(ui, shell, cam, "coming back to Vault reads the notes again", |_, s| s.sky.galaxy.dots.len() == 1);
        shell.config.notes_folder = None;
        shell.sky.typing = true;
        draw(ui, shell, cam, Vec::new(), None);
        assert!(shell.sky.galaxy.dots.is_empty() && !shell.sky.typing, "a removed folder takes its stars and the search with it");
        until(ui, shell, cam, "no folder", |ui, _| said(ui, "sky-message") == NO_FOLDER);
        let at = has(ui, "sky-choose").unwrap();
        assert!(matches!(draw(ui, shell, cam, Vec::new(), Some(at)), Some(Action::NotesFolder(None))));
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_reload_during_the_first_load_never_says_the_folder_is_empty() {
        let (base, mut ui, mut shell, mut cam) = vault("first", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        for _ in 0..800 {
            shell.sky.stale = true;
            draw(ui, shell, cam, Vec::new(), None);
            assert_eq!(said(ui, "sky-message"), "");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(shell.sky.count, "6 notes");
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_folder_that_cannot_be_read_leaves_what_is_hidden_in_another() {
        let (base, mut ui, mut shell, mut cam) = vault("other", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        let gone = base.with_extension("gone");
        shell.config.projects.push(crate::config::Project { folder: base.clone(), notes: Some(gone.clone()), ..Default::default() });
        shell.config.vault_hidden = vec![base.join("home")];
        until(ui, shell, cam, "one folder is hidden", |_, s| s.sky.count == "4 notes");
        shell.vault_view.root = Some(gone);
        until(ui, shell, cam, "the other place is missing", |ui, _| said(ui, "sky-choose") == "Choose again");
        shell.sky.menu = Some((Which::Hide, Rect::new(300.0, 700.0, 80.0, 30.0), Menu::default()));
        (0..40).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        let at = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.key.ends_with("Show every folder")).map(|a| Vec2::new(a.rect.x + 20.0, a.rect.y + a.rect.h * 0.5)).unwrap();
        draw(ui, shell, cam, Vec::new(), Some(at));
        assert_eq!(shell.config.vault_hidden, [base.join("home")]);
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_chosen_star_keeps_its_place_in_the_list_and_a_quick_undo_settles() {
        let (base, mut ui, mut shell, mut cam) = vault("place", &NOTES);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |_, s| s.sky.count == "6 notes");
        until(ui, shell, cam, "the notes folder is kept", |_, s| !s.sessions.vault_view()["place"].is_null());
        (0..3).for_each(|_| _ = draw(ui, shell, cam, vec![Key::Named(NamedKey::ArrowDown)], None));
        let at = shell.sky.at.unwrap();
        assert_eq!(shell.sky.pos, 2);
        shell.sky.pick.days = 7;
        draw(ui, shell, cam, Vec::new(), None);
        assert_eq!((shell.sky.at, shell.sky.order[shell.sky.pos]), (Some(at), at));
        shell.sky.pick.days = 0;
        draw(ui, shell, cam, Vec::new(), None);
        assert!(shell.sky.keep_at.is_none(), "nothing is left to save");
        shell.sky.typing = true;
        draw(ui, shell, cam, typed("certificate").into_iter().chain([Key::Named(NamedKey::Enter)]).collect(), None);
        until(ui, shell, cam, "Enter waits for the words typed before it", |_, s| s.sky.at.is_some_and(|i| s.sky.atlas.nodes[i].path == "work/release.md"));
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn names_never_overlap_and_a_click_opens_the_star() {
        let notes: Vec<(String, String)> = (0..600).map(|i| (format!("f{}/a note with a long name {i}.md", i % 5), format!("note {i}"))).collect();
        let notes: Vec<(&str, &str)> = notes.iter().map(|n| (n.0.as_str(), n.1.as_str())).collect();
        let (base, mut ui, mut shell, mut cam) = vault("names", &notes);
        let (ui, shell, cam) = (&mut ui, &mut shell, &mut cam);
        until(ui, shell, cam, "every star shows", |_, s| s.sky.count == "600 notes");
        (0..5).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
        assert!(ui.access.iter().any(|a| a.key == "sky-group:f0"), "far away the folders are named");
        for (i, dist) in [(3, 9.0), (100, 14.0), (300, 6.0)] {
            cam.look(shell.sky.atlas.nodes[i].pos, dist, true);
            (0..40).for_each(|_| _ = draw(ui, shell, cam, Vec::new(), None));
            let names: Vec<Rect> = ui.access.iter().filter(|a| a.key.starts_with("sky:")).map(|a| a.rect).collect();
            assert!(names.len() > 3, "{} names at {dist}", names.len());
            for (k, r) in names.iter().enumerate() {
                assert!(names[k + 1..].iter().all(|o| !o.overlaps(r)), "two names overlap");
            }
        }
        let (at, i) = (shell.sky.spots[0].0, shell.sky.spots[0].1);
        let p = Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5);
        assert_eq!(shell.sky_star(ui, p), Some(i));
        shell.sky_open(ui, i);
        assert!(shell.top().file.is_some() && shell.sky.at == Some(i));
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn hiding_a_folder_hides_what_is_in_it_and_one_inside_can_come_back() {
        let root = PathBuf::from("/notes");
        let all: Vec<(String, usize)> = ["", "a", "a/x", "a/y", "ab"].map(|f| (f.to_string(), 1)).into();
        let off = |h: &[PathBuf]| all.iter().filter(|f| hides(h, &root, &f.0)).map(|f| f.0.clone()).collect::<Vec<_>>();
        let mut hidden = Vec::new();
        toggle_hidden(&mut hidden, &root, "a", &all);
        assert_eq!(off(&hidden), ["a", "a/x", "a/y"]);
        toggle_hidden(&mut hidden, &root, "a/x", &all);
        assert_eq!(off(&hidden), ["a/y"]);
        toggle_hidden(&mut hidden, &root, "", &all);
        assert_eq!(off(&hidden), ["", "a/y"]);
        toggle_hidden(&mut hidden, &root, "", &all);
        toggle_hidden(&mut hidden, &root, "a", &all);
        assert_eq!(hidden, [root.join("a")]);
    }

    #[test]
    fn a_note_an_agent_reads_or_edits_blinks() {
        let mut sky = Sky::new(0);
        sky.by_path.insert("work/plan.md".into(), 0);
        let root = std::env::temp_dir().join("notes");
        let mut store = Store::default();
        store.apply("a", crate::agents::AgentEvent::Init { source: Source::External, folder: root.clone(), model: String::new(), mode: String::new() });
        sky.watch(&store, &root, 1.0);
        let step = |arg: String, tool: &str| crate::agents::AgentEvent::Step(crate::agents::Step { tool: tool.into(), arg, ..Default::default() });
        store.apply("a", step(root.join("work").join("plan.md").to_string_lossy().into_owned(), "Read"));
        sky.watch(&store, &root, 2.0);
        assert!(sky.blinks == [(0, 2.0)] && sky.refresh.is_none());
        store.apply("a", step("work/plan.md".into(), "Edit"));
        sky.watch(&store, &root, 3.0);
        assert!(sky.blinks == [(0, 3.0)] && sky.refresh.is_some(), "an edit also reads the notes again");
        store.apply("a", step("other.md".into(), "Read"));
        sky.watch(&store, &root, 4.0);
        assert_eq!(sky.blinks, [(0, 3.0)]);
        (sky.refresh, sky.blinks) = (None, Vec::new());
        let file = root.join("work").join("plan.md").to_string_lossy().into_owned();
        let call = |id: &str, name: &str| serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": {"file_path": file}}]}});
        store.apply_line("a", &call("t1", "Read"));
        sky.watch(&store, &root, 5.0);
        assert!(sky.blinks == [(0, 5.0)] && sky.refresh.is_none(), "Claude's own calls name the whole path");
        store.apply_line("a", &call("t2", "Edit"));
        sky.watch(&store, &root, 6.0);
        sky.refresh = None;
        store.apply("a", crate::agents::AgentEvent::File { path: file.clone(), added: 1, removed: 0, hunks: Vec::new() });
        sky.watch(&store, &root, 90.0);
        assert!(sky.blinks == [(0, 90.0)] && sky.refresh.is_some(), "an edit allowed later is read when it lands");
        let old = crate::agents::Step { tool: "Read".into(), arg: file, at: 5, ..Default::default() };
        store.apply("a", crate::agents::AgentEvent::Step(old));
        sky.watch(&store, &root, 95.0);
        assert_eq!(sky.blinks, [(0, 90.0)], "a chat read from disk does not blink for what it did long ago");
    }
}
