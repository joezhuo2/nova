use crate::privacy::{Kind, Name};
use super::source_card::{Line, Press, listed, since, title};
use super::*;
use crate::agents::git::{self, Tree};
use std::sync::MutexGuard;

const NONE: &str = "No extra worktrees. When an agent works in its own git worktree of one of your projects, it shows up here";
const HEADS: [&str; 2] = ["Time", "Project"];
const EVERY: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Trees {
    pub(super) list: Vec<Tree>,
    busy: bool,
    asked: Option<Instant>,
    removing: HashSet<PathBuf>,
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

pub fn lock(hub: &Hub) -> MutexGuard<'_, Trees> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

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

fn demo() -> Vec<Tree> {
    let now = crate::context::now();
    let projects = crate::agents::demo::projects();
    let tree = |i: usize, name: &str, branch: &str, mins: u64, changed, locked| Tree { root: projects[i].folder.clone(), path: projects[i].folder.join(".claude").join("worktrees").join(name), branch: branch.into(), at: now.saturating_sub(mins * 60), changed: Some(changed), locked, gone: false };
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
        let is_demo = self.repos.demo.is_some();
        let (trees, busy, asked) = self.known_trees(v.store);
        let removing = lock(&self.code.trees).removing.clone();
        let busy = busy || !removing.is_empty();
        let now = crate::context::now();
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
                chips.push((rules_card::ADD, "New chat here", "Starts a chat in the worktree's folder"));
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
