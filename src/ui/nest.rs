use crate::agents::import::{Old, home, owner};
use crate::agents::{Agent, Source, Store};
use crate::config::{Config, folder_name, in_wsl};
use super::{FastMap as HashMap, FastSet as HashSet};
use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub const TEMP: &str = "Temporary folders";
pub const ACTIVE: &str = "Active work";
pub const ARCHIVED: &str = "Archived folders";
const STORED: &str = "archived:";

#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    pub parent: String,
    pub name: String,
    pub key: String,
}

impl Seat {
    pub fn stored(root: &Path, sub: &str) -> Seat {
        let key = format!("{STORED}{}", root.display());
        match sub {
            "" => Seat { parent: String::new(), name: String::new(), key },
            _ => Seat { name: sub.into(), key: format!("{key}\n{sub}"), parent: key },
        }
    }

    pub fn shelf(&self) -> Option<(&Path, &str)> {
        let (root, sub) = self.key.strip_prefix(STORED).map(|k| k.split_once('\n').unwrap_or((k, "")))?;
        Some((Path::new(root), sub))
    }
}

pub fn closed(collapsed: &[PathBuf], f: &Path) -> bool {
    collapsed.iter().any(|c| c == f) != (f == Path::new(ARCHIVED))
}

#[derive(Default)]
pub struct Nest {
    pub groups: Vec<(PathBuf, Vec<Old>)>,
    pub kin: Vec<Old>,
    pub under: HashMap<String, Seat>,
    pub away: HashSet<String>,
    homes: HashMap<String, PathBuf>,
    hosts: HashSet<String>,
}

pub struct Folder<'a> {
    pub seat: &'a Seat,
    pub chats: Vec<&'a Agent>,
    pub olds: Vec<&'a Old>,
}

#[derive(Default)]
pub struct Tree<'a> {
    pub active: HashSet<&'a str>,
    lost: HashSet<&'a str>,
    homes: Option<&'a HashMap<String, PathBuf>>,
    pub kids: HashMap<&'a str, Vec<Folder<'a>>>,
    at: HashMap<&'a str, usize>,
}

impl<'a> Tree<'a> {
    pub fn place(&self, a: &'a Agent) -> &'a Path {
        if self.active.contains(a.id.as_str()) { Path::new(ACTIVE) } else { self.home(a) }
    }

    pub fn home(&self, a: &'a Agent) -> &'a Path {
        if self.lost.contains(a.id.as_str()) { Path::new(TEMP) } else { self.homes.and_then(|m| m.get(&a.id)).unwrap_or(&a.home) }
    }

    fn folder(&mut self, seat: &'a Seat) -> &mut Folder<'a> {
        let list = self.kids.entry(&seat.parent).or_default();
        let i = *self.at.entry(&seat.key).or_insert_with(|| {
            list.push(Folder { seat, chats: Vec::new(), olds: Vec::new() });
            list.len() - 1
        });
        &mut list[i]
    }
}

pub fn arrange<'a>(nest: &'a Nest, list: &mut Vec<&'a Agent>, rest: &mut Vec<(&'a Path, Vec<&'a Old>)>, kin: Vec<&'a Old>) -> Tree<'a> {
    let mut tree = Tree { homes: Some(&nest.homes), ..Tree::default() };
    let shown: HashSet<&str> = list.iter().map(|a| a.id.as_str()).chain(rest.iter().flat_map(|g| &g.1).map(|o| o.id.as_str())).filter(|id| nest.hosts.contains(*id)).collect();
    let seat = |id: &str| nest.under.get(id).filter(|s| shown.contains(s.parent.as_str()));
    list.retain(|&a| match (seat(&a.id), nest.under.contains_key(&a.id)) {
        (Some(s), _) => {
            tree.folder(s).chats.push(a);
            false
        }
        (None, lost) => {
            if lost {
                tree.lost.insert(&a.id);
            }
            true
        }
    });
    let mut lost = Vec::new();
    for o in kin {
        match seat(&o.id) {
            Some(s) => tree.folder(s).olds.push(o),
            None => lost.push(o),
        }
    }
    if !lost.is_empty() {
        match rest.iter_mut().find(|g| g.0 == Path::new(TEMP)) {
            Some(g) => {
                g.1.extend(lost);
                g.1.sort_by(|a, b| b.when.cmp(&a.when));
            }
            None => rest.push((Path::new(TEMP), lost)),
        }
    }
    tree
}

pub type Shelf<'a> = (&'a Path, std::collections::BTreeMap<String, (Vec<&'a Agent>, Vec<&'a Old>)>);

impl Nest {
    pub fn shelves<'a>(&'a self, folders: &'a [(PathBuf, u64)], chats: &[&'a Agent], olds: &[&'a Old]) -> Vec<Shelf<'a>> {
        let mut out: Vec<(&Path, u64, _)> = folders.iter().map(|f| (f.0.as_path(), f.1, std::collections::BTreeMap::new())).collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.1));
        let mut out: Vec<Shelf> = out.into_iter().map(|s| (s.0, s.2)).collect();
        let homes: HashMap<&str, &Path> = chats.iter().map(|a| (a.id.as_str(), a.home.as_path())).chain(olds.iter().map(|o| (o.id.as_str(), o.home.as_path()))).collect();
        let home = |id: &str| self.homes.get(id).map(PathBuf::as_path).filter(|f| *f != Path::new(TEMP)).into_iter().chain(homes.get(id).copied()).collect::<Vec<_>>();
        let find = |id: &str| home(id).into_iter().find_map(|h| folders.iter().find_map(|f| Some((f.0.as_path(), h.strip_prefix(&f.0).ok()?))));
        let spot = |id: &str| match self.under.get(id) {
            Some(s) if find(&s.parent).is_some() => find(&s.parent).map(|(root, _)| (root, s.name.clone())),
            _ => find(id).map(|(root, sub)| (root, sub.iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join("/"))),
        };
        let mut seat = |id: &str, put: &dyn Fn(&mut (Vec<&'a Agent>, Vec<&'a Old>))| {
            if let Some((root, sub)) = spot(id) && let Some(s) = out.iter_mut().find(|s| s.0 == root) {
                put(s.1.entry(sub).or_default());
            }
        };
        chats.iter().for_each(|&a| seat(&a.id, &|s| s.0.push(a)));
        olds.iter().for_each(|&o| seat(&o.id, &|s| s.1.push(o)));
        out
    }
}

fn roots(store: &Store) -> impl Iterator<Item = &Agent> {
    store.agents.iter().filter(|a| a.parent.is_none())
}

pub fn sign(store: &Store, olds: &[Old], config: &Config) -> u64 {
    let mut h = super::hasher();
    (olds.as_ptr() as usize, olds.len(), &config.folder, &config.recent, &config.archived_folders, &config.merged_folders).hash(&mut h);
    config.projects.iter().for_each(|p| (&p.folder, &p.folders).hash(&mut h));
    roots(store).for_each(|a| (&a.id, a.home.as_os_str(), &a.made_by, a.scripted, a.source == Source::Spawned, store.called.get(&a.id)).hash(&mut h));
    h.finish()
}

pub fn started<'a>(store: &'a Store, made: &'a HashMap<String, String>) -> impl Iterator<Item = &'a Path> {
    roots(store).filter(|a| a.source == Source::Spawned && a.made_by.is_none() && !store.called.contains_key(&a.id) && !made.contains_key(&a.id)).map(|a| a.home.as_path()).filter(|f| !crate::usage::placed(&f.to_string_lossy()))
}

struct One<'a> {
    home: &'a Path,
    by: Option<&'a str>,
    hand: bool,
}

struct Spot<'a> {
    top: bool,
    rows: bool,
    moved: Option<&'a PathBuf>,
    scratch: Option<&'a Path>,
    away: bool,
}

fn scratch(home: &Path) -> Option<&Path> {
    home.ancestors().find(|d| d.parent().is_some_and(|p| p.ends_with("nova/scratch")))
}

pub fn nest(store: &Store, olds: &[Old], config: &Config, made: &HashMap<String, String>, used: &[PathBuf]) -> Nest {
    let mut all: HashMap<&str, One> = olds.iter().map(|o| (o.id.as_str(), One { home: &o.home, by: made.get(&o.id).or(o.by.as_ref()).map(String::as_str), hand: o.hand })).collect();
    for a in roots(store) {
        let old = all.get(a.id.as_str());
        let by = store.called.get(&a.id).or(made.get(&a.id)).or(a.made_by.as_ref()).map(String::as_str).or(old.and_then(|o| o.by));
        let hand = a.source == Source::Spawned || (!a.scripted && old.is_none_or(|o| o.hand));
        all.insert(&a.id, One { home: &a.home, by, hand });
    }
    let projects: HashSet<PathBuf> = config.projects.iter().flat_map(|p| std::iter::once(&p.folder).chain(&p.folders)).map(|f| home(f)).collect();
    let chosen: HashSet<PathBuf> = config.folder.iter().chain(&config.recent).map(|f| home(f)).chain(used.iter().cloned()).collect();
    let homes: HashSet<&Path> = all.values().map(|o| o.home.as_os_str()).collect::<HashSet<_>>().into_iter().map(Path::new).collect();
    let beside = |f: &Path| {
        let name = f.file_name()?.to_str()?;
        name.rmatch_indices('-').map(|(i, _)| f.with_file_name(&name[..i])).find(|d| homes.contains(d.as_path()))
    };
    let mine = homes.iter().filter(|f| !projects.contains(**f) && !chosen.contains(**f));
    let mut moved: HashMap<PathBuf, PathBuf> = mine.filter_map(|f| Some((f.to_path_buf(), if in_wsl(f) { beside(f) } else { owner(f) }?))).collect();
    let mut merged: HashSet<&OsStr> = HashSet::default();
    for f in homes.iter().filter(|_| !config.merged_folders.is_empty()) {
        if let Some(to) = config.merged_into(moved.get(*f).map_or(*f, PathBuf::as_path)) {
            moved.insert(f.to_path_buf(), to.clone());
            merged.insert(f.as_os_str());
        }
    }
    let row = |f: &Path| moved.get(f).cloned().unwrap_or_else(|| f.into());
    let by_hand: HashSet<&OsStr> = all.values().filter(|o| o.hand && o.by.is_none()).map(|o| o.home.as_os_str()).collect();
    let own: HashSet<PathBuf> = chosen.into_iter().chain(by_hand.into_iter().map(|f| row(Path::new(f)))).filter(|f| !crate::usage::placed(&f.to_string_lossy())).collect();
    let top = |f: &Path| f.as_os_str().is_empty() || projects.contains(f) || own.contains(f);

    // thousands of chats share a few folders, and comparing paths part by part is slow, so each folder is looked at once
    let spots: HashMap<&OsStr, Spot> = homes.iter().map(|f| {
        let moved = moved.get(*f);
        let spot = Spot { top: top(f), rows: merged.contains(f.as_os_str()) || top(moved.map_or(*f, PathBuf::as_path)), moved, scratch: scratch(f), away: config.put_away(f) };
        (f.as_os_str(), spot)
    }).collect();
    let spot = |o: &One| &spots[o.home.as_os_str()];
    let mut owners: HashMap<&Path, Option<&str>> = HashMap::default();
    for (id, o) in all.iter().filter(|(_, o)| spot(o).scratch == Some(o.home)) {
        owners.entry(o.home).and_modify(|one| *one = None).or_insert(Some(id));
    }
    let parent = |id: &str| {
        let o = all.get(id)?;
        let known = |p: &&str| *p != id && all.contains_key(p);
        let inside = || o.home.iter().rev().filter_map(|c| c.to_str()).filter(|c| c.len() == 36).find(known);
        let owned = || spot(o).scratch.filter(|s| *s != o.home).and_then(|s| *owners.get(s)?).filter(known);
        o.by.filter(known).or_else(inside).or_else(owned)
    };
    let host = |id: &str| {
        let mut p = parent(id)?;
        for _ in 0..8 {
            match parent(p).filter(|_| !spot(&all[p]).top) {
                Some(next) => p = next,
                None => return (p != id).then_some(p),
            }
        }
        None
    };
    let mut out = Nest::default();
    for (id, o) in all.iter().filter(|(_, o)| !spot(o).top) {
        match host(id) {
            Some(p) => {
                let name = folder_name(o.home).unwrap_or_else(|| "Scratch folder".into());
                _ = out.under.insert(id.to_string(), Seat { parent: p.into(), key: format!("{p}/{name}"), name: crate::config::folder_shown(o.home).unwrap_or(name) });
            }
            None if spot(o).rows => {}
            None => _ = out.homes.insert(id.to_string(), TEMP.into()),
        }
    }
    let mut at: HashMap<&Path, usize> = HashMap::default();
    for o in olds {
        if out.under.contains_key(&o.id) {
            out.kin.push(o.clone());
            continue;
        }
        let f = if out.homes.contains_key(&o.id) { Path::new(TEMP) } else { moved.get(&o.home).unwrap_or(&o.home) };
        let i = *at.entry(f).or_insert_with(|| {
            out.groups.push((f.into(), Vec::new()));
            out.groups.len() - 1
        });
        out.groups[i].1.push(o.clone());
    }
    out.groups.sort_by_key(|g| g.0 == Path::new(TEMP));
    out.hosts = out.under.values().map(|s| s.parent.clone()).collect();
    for (id, o) in &all {
        if let Some(to) = spot(o).moved.filter(|_| !out.homes.contains_key(*id)) {
            out.homes.insert(id.to_string(), to.clone());
        }
    }
    let put = |(id, o): &(&&str, &One)| spot(o).away || out.homes.get(**id).is_some_and(|f| config.put_away(f));
    out.away = all.iter().filter(put).map(|(id, _)| id.to_string()).collect();
    let guests: Vec<String> = out.under.iter().filter(|(_, s)| out.away.contains(&s.parent)).map(|(id, _)| id.clone()).collect();
    out.away.extend(guests);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentEvent;
    use crate::config::home_of;
    use std::time::SystemTime;

    fn old(id: &str, folder: &str, by: Option<&str>, hand: bool) -> Old {
        Old { id: id.into(), provider: "claude", title: id.into(), folder: folder.into(), home: folder.into(), by: by.map(String::from), hand, model: String::new(), when: SystemTime::UNIX_EPOCH, path: PathBuf::new() }
    }

    fn settled(olds: &[Old], config: &Config) -> Nest {
        nest(&Store::default(), olds, config, &HashMap::default(), &[])
    }

    fn groups(n: &Nest) -> Vec<(&str, Vec<&str>)> {
        n.groups.iter().map(|g| (g.0.to_str().unwrap(), g.1.iter().map(|o| o.id.as_str()).collect())).collect()
    }

    fn seat<'a>(n: &'a Nest, id: &str) -> Option<(&'a str, &'a str)> {
        n.under.get(id).map(|s| (s.parent.as_str(), s.name.as_str()))
    }

    #[test]
    fn a_folder_dropped_on_another_gives_it_all_its_chats_until_it_is_taken_out() {
        let olds = [old("a", "/w/api", None, true), old("b", "/w/web", None, true), old("c", "/w/docs", None, true)];
        let mut config = Config { folder_order: vec!["/w/web".into(), "/w/api".into()], ..Config::default() };
        config.merge_folder(Path::new("/w/web"), Path::new("/w/api"));
        assert_eq!(groups(&settled(&olds, &config)), [("/w/api", vec!["a", "b"]), ("/w/docs", vec!["c"])]);
        config.merge_folder(Path::new("/w/api"), Path::new("/w/docs"));
        assert_eq!(groups(&settled(&olds, &config)), [("/w/docs", vec!["a", "b", "c"])], "what was dropped on it before goes along");
        config.merge_folder(Path::new("/w/docs"), Path::new("/w/api"));
        assert_eq!(groups(&settled(&olds, &config)), [("/w/api", vec!["a", "b", "c"])], "the other way round is no loop");
        config.merged_folders.clear();
        assert_eq!(groups(&settled(&olds, &config)).len(), 3);
    }

    #[test]
    fn a_scripted_session_nests_under_the_one_that_ran_it_and_an_orphan_is_temporary() {
        let olds = [old("lead", "/code/nova", None, true), old("w1", "/pub/neb/1/work", Some("lead"), false), old("w2", "/pub/neb/2/work", Some("lead"), false), old("w3", "/pub/neb/3/work", None, false), old("w4", "/pub/neb/4/work", Some("gone"), false), old("here", "/code/nova", Some("lead"), false), old("deep", "/pub/neb/1/work/sub", Some("w1"), false)];
        let n = settled(&olds, &Config::default());
        assert_eq!(groups(&n), [("/code/nova", vec!["lead", "here"]), (TEMP, vec!["w3", "w4"])], "a session in a real folder stays in it");
        assert_eq!([seat(&n, "w1"), seat(&n, "w2"), seat(&n, "deep")], [Some(("lead", "work")), Some(("lead", "work")), Some(("lead", "sub"))]);
        assert_eq!(n.under["w1"].key, n.under["w2"].key, "two folders with one name share a row");
    }

    #[test]
    fn a_folder_is_real_when_the_user_chose_it_or_worked_in_it_by_hand() {
        let olds = [old("a", "/code/scratch-pad", None, true), old("b", "/code/agent-tools", None, true), old("c", "/code/scratch-bot", None, false), old("d", "/code/picked", None, false), old("e", "/tmp/bench", None, true), old("f", "/tmp/kept", None, false)];
        let project = |f: &str| crate::config::Project { folder: f.into(), ..Default::default() };
        let config = Config { recent: vec!["/code/picked".into(), "/tmp/bench".into()], projects: vec![project("/tmp/kept")], ..Config::default() };
        assert_eq!(groups(&settled(&olds, &config)), [("/code/scratch-pad", vec!["a"]), ("/code/agent-tools", vec!["b"]), ("/code/picked", vec!["d"]), ("/tmp/kept", vec!["f"]), (TEMP, vec!["c", "e"])]);
    }

    #[test]
    fn a_path_and_a_call_name_the_parent_too() {
        let id = "77c12c55-9882-4367-8a68-1701e0ac4191";
        let pad = format!("/tmp/claude/87f9/{id}/scratchpad/work");
        let olds = [old(id, "/code/nova", None, true), old("pad", &pad, None, false), old("own", "/x/nova/scratch/1-2", None, false), old("in", "/x/nova/scratch/1-2/live", None, false), old("t1", "/x/nova/scratch/3-4", None, false), old("t2", "/x/nova/scratch/3-4", None, false), old("which", "/x/nova/scratch/3-4/live", None, false), old("called", "/tmp/one", None, false)];
        let made = HashMap::from_iter([("called".to_string(), id.to_string())]);
        let n = nest(&Store::default(), &olds, &Config::default(), &made, &[]);
        assert_eq!([seat(&n, "pad"), seat(&n, "called"), seat(&n, "in"), seat(&n, "which")], [Some((id, "work")), Some((id, "one")), Some(("own", "live")), None], "two chats of one scratch folder are no answer");
        assert_eq!(groups(&n)[1], (TEMP, vec!["own", "t1", "t2", "which"]));
    }

    #[test]
    fn live_chats_nest_like_saved_ones_and_leave_a_hidden_parent() {
        let mut store = Store::default();
        let init = |source, folder: &str| AgentEvent::Init { source, folder: folder.into(), model: String::new(), mode: String::new() };
        store.apply("lead", init(Source::Spawned, "/code/nova"));
        store.apply("work", init(Source::External, "/pub/neb/1/work"));
        store.apply_line("work", &serde_json::json!({"type": "derived-from", "sessions": [{"type": "session", "id": "lead", "via": "subprocess"}]}));
        store.apply("thread", init(Source::Spawned, "/pub/other"));
        store.called.insert("thread".into(), "lead".into());
        assert_eq!(started(&store, &HashMap::default()).collect::<Vec<_>>(), [Path::new("/code/nova")]);
        let olds = [old("past", "/pub/neb/9/work", Some("lead"), false)];
        let n = nest(&store, &olds, &Config::default(), &HashMap::default(), &[]);
        let all: Vec<&Agent> = store.agents.iter().collect();
        let (mut list, mut rest) = (all.clone(), Vec::new());
        let tree = arrange(&n, &mut list, &mut rest, n.kin.iter().collect());
        assert_eq!((list.len(), rest.len()), (1, 0));
        assert_eq!(tree.kids["lead"].iter().map(|f| (f.seat.name.as_str(), f.chats.len(), f.olds.len())).collect::<Vec<_>>(), [("work", 1, 1), ("other", 1, 0)]);
        let (mut list, mut rest) = (all[1..].to_vec(), Vec::new());
        let tree = arrange(&n, &mut list, &mut rest, n.kin.iter().collect());
        assert!(list.len() == 2 && list.iter().all(|&a| tree.place(a) == Path::new(TEMP)), "a search or an archived parent still leaves them findable");
        assert_eq!(rest.iter().map(|g| (g.0, g.1.len())).collect::<Vec<_>>(), [(Path::new(TEMP), 1)]);
    }

    #[test]
    fn a_build_folder_and_a_former_sibling_worktree_join_their_repo_unless_chosen() {
        let repo = home_of(Path::new(env!("CARGO_MANIFEST_DIR"))).to_string_lossy().replace('\\', "/");
        let (work, picked) = (format!("{repo}/target/none/work"), format!("{repo}/target/none/picked"));
        let code = "//wsl.localhost/None/code";
        let (api, fix, notes) = (format!("{code}/api"), format!("{code}/api-fix"), format!("{code}/notes-old"));
        let olds = [old("r", &repo, None, true), old("w", &work, None, true), old("s", &work, None, false), old("kid", &work, Some("r"), false), old("p", &picked, None, true), old("a", &api, None, true), old("f", &fix, None, true), old("n", &notes, None, true)];
        let config = Config { recent: vec![picked.clone().into()], ..Config::default() };
        let n = settled(&olds, &config);
        assert_eq!(groups(&n), [(repo.as_str(), vec!["r", "w", "s"]), (picked.as_str(), vec!["p"]), (api.as_str(), vec!["a", "f"]), (notes.as_str(), vec!["n"])]);
        assert_eq!(seat(&n, "kid"), Some(("r", "work")));
        let mut store = Store::default();
        store.apply("live", AgentEvent::Init { source: Source::Spawned, folder: fix.clone().into(), model: String::new(), mode: String::new() });
        let mut list: Vec<&Agent> = store.agents.iter().collect();
        let n = nest(&store, &olds, &config, &HashMap::default(), &[]);
        let tree = arrange(&n, &mut list, &mut Vec::new(), Vec::new());
        assert_eq!(tree.place(list[0]), Path::new(&api), "a live chat sits in the group of the saved ones");
    }
}
