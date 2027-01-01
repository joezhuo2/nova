use crate::privacy::{Kind, Name};
use super::review_card::{Chip, chip};
use super::source_card::{Line, Press, Sort, listed, since, title};
use super::*;
use crate::agents::git::{self, Tree};
use crate::joint::{Crew, tree::{self, Ask, Item}};

const NONE: &str = "No extra worktrees. When an agent works in its own git worktree of one of your projects, it shows up here";
const HEADS: [&str; 2] = ["Time", "Project"];
const NO_THREADS: &str = "No finished thread has a worktree. Once a coordinator resolves a thread, its worktree can be cleaned up here";
const EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Default, PartialEq)]
enum Tidy {
    #[default]
    Off,
    Checking,
    Ready(Vec<Item>),
    Removing(Vec<Item>),
}

#[derive(Default)]
pub struct Trees {
    pub(super) list: Vec<Tree>,
    busy: bool,
    asked: Option<Instant>,
    removing: HashSet<PathBuf>,
    tidy: Tidy,
    pub said: Vec<(bool, String)>,
}

impl Trees {
    pub fn names(&self, each: &mut dyn FnMut(Name)) {
        for t in &self.list {
            [&t.root, &t.path].into_iter().for_each(|f| each(Name::Dir(f)));
            each(Name::Text(Kind::Branch, "", &t.branch));
        }
    }
}

pub type Hub = Arc<Mutex<Trees>>;

fn refresh(hub: &Hub, folders: impl FnOnce() -> Vec<PathBuf>) {
    let mut t = lock(hub);
    if cfg!(test) || t.busy || t.asked.is_some_and(|a| a.elapsed() < EVERY) {
        return;
    }
    (t.busy, t.asked) = (true, Some(Instant::now()));
    drop(t);
    let (hub, folders) = (hub.clone(), folders());
    std::thread::spawn(move || {
        let mut found: Vec<Tree> = Vec::new();
        for f in folders.iter().filter(|f| f.is_dir()) {
            for t in git::output(f, "git", &["worktree", "list", "--porcelain"]).map_or(Vec::new(), |s| git::linked_trees(&s)) {
                if !found.iter().any(|o| o.path == t.path) {
                    found.push(t);
                }
            }
        }
        for t in &mut found {
            if !t.gone {
                git::look_at_tree(t);
            }
        }
        let mut t = lock(&hub);
        (t.list, t.busy) = (found, false);
    });
}

fn remove(hub: &Hub, tree: Tree) {
    let mut t = lock(hub);
    if !t.removing.insert(tree.path.clone()) {
        return;
    }
    drop(t);
    let hub = hub.clone();
    std::thread::spawn(move || {
        let done = git::remove_worktree(&tree.root, &tree.path);
        let mut t = lock(&hub);
        t.removing.remove(&tree.path);
        if done.is_ok() {
            t.list.retain(|o| o.path != tree.path);
        }
        t.said.push(match done {
            Ok(()) => (true, format!("Removed the worktree {}; the branch {} stays", crate::privacy::place(&tree.path), crate::privacy::branch(&tree.branch))),
            Err(e) => (false, format!("Could not remove the worktree: {}", crate::pr::clean(e.trim_start_matches("fatal: "), 300))),
        });
    });
}

fn check(hub: &Hub, crew: Crew) {
    lock(hub).tidy = Tidy::Checking;
    let hub = hub.clone();
    std::thread::spawn(move || {
        let items = crew.check();
        let mut t = lock(&hub);
        if t.tidy == Tidy::Checking {
            t.tidy = Tidy::Ready(items);
        }
    });
}

fn again(now: &[Item], item: &Item) -> Result<Item, String> {
    let same = now.iter().find(|n| n.ask.path == item.ask.path).ok_or("its thread is open again")?;
    Ok(Item { ask: same.ask.clone(), ..item.clone() })
}

fn sweep(hub: &Hub, items: Vec<Item>, crew: Crew) {
    lock(hub).tidy = Tidy::Removing(items.clone());
    let hub = hub.clone();
    std::thread::spawn(move || {
        let (mut gone, mut failed) = (Vec::new(), Vec::new());
        let now = crew.check();
        for i in items.iter().filter(|i| i.keep.is_none()) {
            match again(&now, i).and_then(|i| tree::remove(&i)) {
                Ok(()) => gone.push(i.ask.path.clone()),
                Err(e) => failed.push(format!("{}: {}", crate::privacy::dir(&i.ask.path), crate::pr::clean(&e, 200))),
            }
        }
        let mut t = lock(&hub);
        t.list.retain(|o| !gone.contains(&o.path));
        t.tidy = Tidy::Off;
        let done = format!("Removed {}", inspect::plural(gone.len(), "worktree"));
        t.said.push(if failed.is_empty() { (true, done) } else { (false, format!("{done}. Could not remove {}", failed.join("; "))) });
    });
}

fn demo_items() -> Vec<Item> {
    let item = |t: Tree, title: &str, also: &[&str], keep: Option<&str>| Item { ask: Ask { root: t.root, path: t.path, title: title.into(), held: None }, branch: Some(t.branch), sha: "4f1c2ab90d".into(), also: also.iter().map(|a| a.to_string()).collect(), keep: keep.map(String::from) };
    let [a, b, c]: [Tree; 3] = demo().try_into().unwrap_or_default();
    vec![item(b, "Fix the flaky checkout test", &["target", "node_modules"], None), item(a, "Rate limits", &[], Some("not committed: src/limits.rs, src/main.rs")), item(c, "Sidebar", &[], Some("2 commits are not merged into main, as far as this PC knows"))]
}

fn demo() -> Vec<Tree> {
    let now = crate::util::now();
    let projects = crate::agents::demo::projects();
    let tree = |i: usize, name: &str, branch: &str, mins: u64, changed, locked| Tree { root: projects[i].folder.clone(), path: projects[i].folder.join(".claude").join("worktrees").join(name), branch: branch.into(), at: now.saturating_sub(mins * 60), changed: Some(changed), locked, lock: String::new(), gone: false };
    vec![tree(0, "rate-limit", "feat/rate-limit", 3, 4, false), tree(0, "flaky-checkout", "fix/flaky-checkout", 50, 0, false), tree(1, "sidebar", "feat/sidebar", 1600, 1, true)]
}

fn state(ui: &mut Ui, t: &Tree, removing: bool) -> String {
    match t.changed {
        _ if removing => "Removing…".into(),
        _ if t.gone => "Folder is gone".into(),
        Some(0) => "No changes".into(),
        Some(n) => format!("{} not committed", ui.tally(&format!("worktree:{}", t.path.display()), n, "change")),
        None => "Git could not read it".into(),
    }
}

impl Shell {
    pub fn toggle_worktrees(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.worktrees && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { worktrees: true, ..Panel::default() });
    }

    pub(super) fn tidy_chips(&mut self, ui: &mut Ui, v: &View, row: Rect, pin: Rect) -> Rect {
        let at = Rect { y: row.y + ((row.h - ui.px(ROW)) * 0.5).round(), h: ui.px(ROW), ..row };
        let right = pin.x - ui.px(S8);
        let (hub, is_demo) = (self.code.trees.clone(), self.repos.demo.is_some());
        let tidy = lock(&hub).tidy.clone();
        let (word, tip, off) = match &tidy {
            Tidy::Off => ("Clean up".to_string(), "Lists the worktrees, branches and test folders of finished threads that can go, and asks before removing them", None),
            Tidy::Checking => ("Clean up".into(), "", Some("Checking what is merged and committed…")),
            Tidy::Removing(_) => ("Removing…".into(), "", Some("Removing the listed worktrees")),
            Tidy::Ready(items) => match items.iter().filter(|i| i.keep.is_none()).count() {
                0 => ("Remove".into(), "", Some("Nothing can be removed")),
                n => (format!("Remove {n}"), "Deletes the listed folders and their branches for good", None),
            },
        };
        let (mut left, hit) = chip(ui, Chip { key: "worktrees-tidy", word: &word, tip, off, on: false }, right, at, row);
        if matches!(tidy, Tidy::Ready(_) | Tidy::Checking) {
            let (l, back) = chip(ui, Chip { key: "worktrees-tidy-cancel", word: "Cancel", tip: "Removes nothing", off: None, on: false }, left.x - ui.px(S8), at, row);
            left = l;
            if back {
                lock(&hub).tidy = Tidy::Off;
            }
        }
        match tidy {
            Tidy::Off if hit && is_demo => lock(&hub).tidy = Tidy::Ready(demo_items()),
            Tidy::Off if hit => {
                let crew = self.joint.crew(&self.config, v.store, v.live, None);
                check(&hub, crew);
            }
            Tidy::Ready(_) if hit && is_demo => {
                lock(&hub).tidy = Tidy::Off;
                (self.notice_ok, self.notice) = (true, Some("The demo opens and removes nothing".into()));
            }
            Tidy::Ready(items) if hit => {
                let crew = self.joint.crew(&self.config, v.store, v.live, None);
                sweep(&hub, items, crew);
            }
            _ => {}
        }
        left
    }

    fn tidy_rows(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool, items: &[Item], busy: bool) {
        let mut lines = Vec::new();
        for i in items {
            let name = crate::privacy::dir(&i.ask.path);
            let branch = i.branch.as_deref().map(|b| format!("branch {}", crate::privacy::branch(b))).unwrap_or_default();
            let about = match &i.keep {
                Some(why) => format!("Stays: {why}"),
                None => [format!("Goes: folder, {branch}").trim_end_matches(", ").to_string(), i.also.join(", ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
            };
            lines.push(Line { key: format!("tidy:{}", i.ask.path.display()), text: format!("{name} · {}", i.ask.title), about, tip: crate::privacy::place(&i.ask.path), warn: i.keep.is_none(), sort: (i.keep.is_none() as u64, String::new(), 0), ..Line::default() });
        }
        let go = items.iter().filter(|i| i.keep.is_none()).count();
        let note = if busy { "Removing…".into() } else if items.is_empty() { "Nothing to clean up".into() } else { format!("{} can go for good, {} stay", inspect::plural(go, "worktree"), items.len() - go) };
        _ = listed(ui, p, area, focused, "worktrees", (&note, busy), &[], &mut Sort::default(), &lines, NO_THREADS);
    }

    pub(super) fn known_trees(&self, store: &Store) -> (Vec<Tree>, bool, bool) {
        let is_demo = self.repos.demo.is_some();
        if !is_demo {
            let folders = || {
                let known = self.config.projects.iter().flat_map(|p| std::iter::once(&p.folder).chain(&p.folders)).chain(store.agents.iter().filter(|a| a.parent.is_none()).map(|a| &a.home));
                let mut seen = HashSet::new();
                known.filter(|f| !f.as_os_str().is_empty() && crate::remote::split(f).is_none() && seen.insert(*f)).cloned().collect()
            };
            refresh(&self.code.trees, folders);
        }
        let t = lock(&self.code.trees);
        let list = if is_demo { demo() } else { t.list.clone() };
        (list, t.busy, t.asked.is_some() || cfg!(test) || is_demo)
    }

    pub(super) fn worktrees_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect, focused: bool) {
        let tidy = lock(&self.code.trees).tidy.clone();
        match &tidy {
            Tidy::Off => {}
            Tidy::Checking => {
                _ = listed(ui, p, area, focused, "worktrees", ("Checking what is merged and committed…", true), &[], &mut Sort::default(), &[], "");
                return;
            }
            Tidy::Ready(items) => return self.tidy_rows(ui, p, area, focused, items, false),
            Tidy::Removing(items) => return self.tidy_rows(ui, p, area, focused, items, true),
        }
        let is_demo = self.repos.demo.is_some();
        let (trees, busy, asked) = self.known_trees(v.store);
        let removing = lock(&self.code.trees).removing.clone();
        let busy = busy || !removing.is_empty();
        let now = crate::util::now();
        let key = |t: &Tree| format!("worktree:{}", t.path.display());
        let chat = |t: &Tree| v.store.agents.iter().filter(|a| a.parent.is_none() && a.folder.starts_with(&t.path)).max_by_key(|a| a.since);
        let mut lines = Vec::new();
        for t in &trees {
            let project = super::super::sessions::group_name(&self.config, &t.root);
            let name = crate::privacy::dir(&t.path);
            let sort = (t.at, project.clone(), 0);
            if self.removing.as_ref().is_some_and(|(k, at)| *k == key(t) && ui.time - at < CONFIRM_SECS) {
                let chips = vec![(CHECK, "Remove", "Deletes the folder; git refuses while it has changes"), (CROSS, "Keep", "Leaves the worktree as it is")];
                lines.push(Line { key: key(t), text: format!("Remove {name}?"), about: format!("The branch {} stays. Files git ignores, such as builds, are deleted with the folder", crate::privacy::branch(&t.branch)), warn: true, chips, sort, ..Line::default() });
                continue;
            }
            let gone = removing.contains(&t.path);
            let used = chat(t).map(title).unwrap_or_default();
            let about = [state(ui, t, gone).as_str(), &project, &crate::privacy::branch(&t.branch), if t.locked { "Locked" } else { "" }, &used].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let mut chips = Vec::new();
            if !t.gone && !gone {
                chips.push((FOLDER_ICON, "Open folder", "Shows the worktree's folder"));
                chips.push((ADD, "New chat here", "Starts a chat in the worktree's folder"));
            }
            if !gone {
                chips.push((CROSS, "Remove worktree", "Deletes the worktree's folder after you confirm; its branch stays"));
            }
            lines.push(Line { key: key(t), text: name, about, side: since(now, t.at), tip: crate::privacy::place(&t.path), chips, sort, ..Line::default() });
        }
        let note = if trees.is_empty() { "Worktrees".to_string() } else { ui.tally("worktrees:count", trees.len(), "worktree") };
        let none = if asked && !busy { NONE } else { "Looking for worktrees…" };
        let press = listed(ui, p, area, focused, "worktrees", (&note, busy), &HEADS, &mut self.code.sorts[1], &lines, none);
        let Some(Press::Chip(i, word)) = press else { return };
        let t = trees[i].clone();
        match word {
            "Remove worktree" => self.removing = Some((key(&t), ui.time)),
            "Keep" => self.removing = None,
            _ if is_demo => (self.removing, self.notice_ok, self.notice) = (None, true, Some("The demo opens and removes nothing".into())),
            "Open folder" => _ = crate::platform::open(&t.path),
            "New chat here" => {
                self.sessions.fresh = Some(t.path);
                p.closing = !p.pinned;
            }
            _ => {
                self.removing = None;
                match v.store.agents.iter().find(|a| a.folder.starts_with(&t.path) && (a.busy() || (v.live)(&a.id))) {
                    Some(a) => (self.notice_ok, self.notice) = (false, Some(format!("Could not remove the worktree: stop {} first, it works there", super::source_card::shown(a)))),
                    None => remove(&self.code.trees, t),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_whose_chat_came_back_after_the_list_was_made_stays() {
        let ask = |held: Option<&str>| crate::joint::tree::Ask { root: "/r".into(), path: "/r/w".into(), title: "T".into(), held: held.map(String::from) };
        let item = |held| Item { ask: ask(held), branch: None, sha: "a".into(), also: Vec::new(), keep: None };
        assert!(again(&[], &item(None)).is_err(), "its thread was opened again");
        assert_eq!(again(&[item(Some("a chat still works there"))], &item(None)).unwrap().ask.held.as_deref(), Some("a chat still works there"));
    }
}
