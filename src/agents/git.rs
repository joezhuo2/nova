use super::diff::Hunk;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::Hash;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ci {
    Passing,
    Failing,
    Pending,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pr {
    pub number: u64,
    pub url: String,
    pub open: bool,
    pub ci: Option<Ci>,
    pub draft: bool,
    pub mergeable: String,
    pub merge_state: String,
    pub review: String,
    pub head: String,
    pub sha: String,
    pub failing: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repo {
    pub branch: String,
    pub main_branch: String,
    pub changed: usize,
    pub main_root: Option<PathBuf>,
    pub pr: Option<Pr>,
}

#[derive(Default)]
pub struct Repos {
    pub demo: Option<Repo>,
    found: Arc<Mutex<HashMap<PathBuf, Option<Repo>>>>,
    asked: HashMap<PathBuf, Instant>,
}

impl Repos {
    pub fn get(&mut self, folder: &Path) -> Option<Repo> {
        if self.demo.is_some() || cfg!(test) || folder.as_os_str().is_empty() {
            return self.demo.clone();
        }
        if self.asked.get(folder).is_none_or(|t| t.elapsed() > EVERY) {
            self.asked.insert(folder.into(), Instant::now());
            let (found, folder) = (self.found.clone(), folder.to_path_buf());
            std::thread::spawn(move || {
                let repo = read(&folder);
                found.lock().unwrap().insert(folder, repo);
            });
        }
        self.found.lock().unwrap().get(folder).cloned().flatten()
    }

    pub fn pending(&self, folder: &Path) -> bool {
        self.asked.contains_key(folder) && !self.found.lock().unwrap().contains_key(folder)
    }

    pub fn refresh(&mut self, folder: &Path) {
        self.asked.remove(folder);
    }
}

pub fn output(folder: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    if program == "git" && strays(folder) {
        return Err("This folder's .git file leads to another computer, so Nova runs no git here".into());
    }
    let guards: &[&str] = if program == "git" { &["-c", "core.fsmonitor=false", "-c", "safe.bareRepository=explicit"] } else { &[] };
    let argv: Vec<&str> = std::iter::once(&program).chain(guards).chain(args).copied().collect();
    let out = crate::remote::output(folder, &argv, None).map_err(|e| e.to_string())?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn strays(folder: &Path) -> bool {
    let dot = folder.ancestors().filter(|_| crate::remote::split(folder).is_none()).map(|d| d.join(".git")).find(|g| g.exists());
    dot.is_some_and(|g| g.is_file() && crate::memory::gitdir(&g).is_none())
}

fn run(folder: &Path, program: &str, args: &[&str]) -> Option<String> {
    output(folder, program, args).ok().map(|s| s.trim().to_string())
}

/// What the Diff tab compares.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum DiffSource {
    #[default]
    Session,
    /// From where `head` (the working tree when None) left `base`.
    Branches { base: String, head: Option<String> },
    Commit(String),
}

#[derive(Clone, Debug, Default)]
pub struct Refs {
    pub main: String,
    pub branches: Vec<String>,
    /// Short hash and subject of the latest commits on HEAD.
    pub commits: Vec<(String, String)>,
}

pub type Files = Vec<(String, Vec<Hunk>)>;

pub fn refs(folder: &Path) -> Option<Refs> {
    let listed = run(folder, "git", &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads", "refs/remotes"])?;
    let branches: Vec<String> = listed.lines().filter(|b| !b.is_empty() && !b.ends_with("/HEAD") && *b != "origin").map(String::from).collect();
    let origin = run(folder, "git", &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).map(|r| r.trim_start_matches("origin/").to_string());
    let main = origin.into_iter().chain(["main".into(), "master".into()]).find(|b| branches.contains(b)).or_else(|| branches.first().cloned()).unwrap_or_default();
    let log = run(folder, "git", &["log", "-n", "40", "--format=%h%x09%s"]).unwrap_or_default();
    let commits = log.lines().filter_map(|l| l.split_once('\t')).map(|(h, s)| (h.to_string(), s.to_string())).collect();
    Some(Refs { main, branches, commits })
}

fn top(folder: &Path) -> Result<String, String> {
    let top = run(folder, "git", &["rev-parse", "--show-toplevel"]).ok_or("Not a git repository")?;
    Ok(if crate::remote::split(folder).is_some() { top } else { top.replace('/', MAIN_SEPARATOR_STR) })
}

/// The files `source` changed, with absolute paths so they match the session's own edits.
pub fn diff(folder: &Path, source: &DiffSource) -> Result<Files, String> {
    let top = top(folder)?;
    let git = |args: &[&str]| output(folder, "git", &[&["-c", "core.quotePath=false"][..], args].concat());
    let text = match source {
        DiffSource::Session => return Ok(Vec::new()),
        DiffSource::Branches { base, head: None } => {
            let from = run(folder, "git", &["merge-base", base, "HEAD"]).ok_or(format!("{base} shares no commit with HEAD"))?;
            git(&["diff", "--no-color", "--no-ext-diff", "-U3", &from])?
        }
        DiffSource::Branches { base, head: Some(head) } => git(&["diff", "--no-color", "--no-ext-diff", "-U3", &format!("{base}...{head}")])?,
        DiffSource::Commit(rev) => git(&["show", "--no-color", "--no-ext-diff", "-U3", "--format=", "--diff-merges=first-parent", rev])?,
    };
    let far = crate::remote::split(folder).is_some();
    let full = |path: String| if far { format!("{}/{path}", top.trim_end_matches('/')) } else { Path::new(&top).join(path.replace('/', MAIN_SEPARATOR_STR)).to_string_lossy().into_owned() };
    Ok(parse_unified(&text).into_iter().map(|(path, hunks)| (full(path), hunks)).collect())
}

/// The new side of `path` as `source` sees it, to fill in the unmodified lines between hunks.
pub fn text(folder: &Path, source: &DiffSource, path: &str) -> Option<String> {
    let rev = match source {
        DiffSource::Session | DiffSource::Branches { head: None, .. } => {
            let at = crate::remote::locate(folder, path).unwrap_or_else(|| PathBuf::from(path));
            return crate::remote::read(&at).ok().and_then(|b| String::from_utf8(b).ok());
        }
        DiffSource::Branches { head: Some(rev), .. } | DiffSource::Commit(rev) => rev,
    };
    let top = top(folder).ok()?;
    let rel = path.replace('\\', "/").strip_prefix(&format!("{}/", top.replace('\\', "/").trim_end_matches('/')))?.to_string();
    output(folder, "git", &["show", &format!("{rev}:{rel}")]).ok()
}

pub fn parse_unified(text: &str) -> Files {
    let name = |p: &str| {
        let p = p.trim_end_matches('\t');
        (p != "/dev/null").then(|| p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(p).to_string())
    };
    let range = |r: &str| {
        let (start, count) = r.split_once(',').unwrap_or((r, "1"));
        (start.parse::<u32>().unwrap_or(0), count.parse::<u32>().unwrap_or(0))
    };
    let mut files: Files = Vec::new();
    let (mut old_name, mut left) = (None, (0u32, 0u32));
    for line in text.lines() {
        if left != (0, 0) {
            let Some(hunk) = files.last_mut().and_then(|f| f.1.last_mut()) else { break };
            match line.as_bytes().first() {
                Some(b'\\') => continue,
                Some(b'-') => left.0 = left.0.saturating_sub(1),
                Some(b'+') => left.1 = left.1.saturating_sub(1),
                _ => left = (left.0.saturating_sub(1), left.1.saturating_sub(1)),
            }
            hunk.lines.push(if line.is_empty() { " ".into() } else { line.into() });
        } else if let Some(rest) = line.strip_prefix("diff --git ") {
            files.push((rest.rsplit_once(" b/").map_or(String::new(), |(_, b)| b.to_string()), Vec::new()));
            old_name = None;
        } else if let Some(p) = line.strip_prefix("--- ") {
            old_name = name(p);
        } else if let (Some(p), Some(file)) = (line.strip_prefix("+++ "), files.last_mut()) {
            file.0 = name(p).or(old_name.take()).unwrap_or_default();
        } else if let (Some(rest), Some(file)) = (line.strip_prefix("@@ -"), files.last_mut()) {
            let mut parts = rest.split(' ');
            let (old_start, old_count) = range(parts.next().unwrap_or_default());
            let (new_start, new_count) = range(parts.next().unwrap_or_default().trim_start_matches('+'));
            file.1.push(Hunk { old_start, new_start, lines: Vec::new() });
            left = (old_count, new_count);
        }
    }
    files.retain(|f| !f.0.is_empty());
    files
}

/// Values loaded on a thread and kept per key, asked again once `every` has passed.
pub struct Cache<K, V> {
    slots: HashMap<K, (Instant, Arc<Mutex<Option<V>>>)>,
}

impl<K, V> Default for Cache<K, V> {
    fn default() -> Self {
        Cache { slots: HashMap::new() }
    }
}

impl<K: Hash + Eq + Clone, V: Clone + Send + 'static> Cache<K, V> {
    pub fn get(&mut self, key: &K, every: Duration, load: impl FnOnce() -> V + Send + 'static) -> Option<V> {
        if self.slots.get(key).is_none_or(|s| s.0.elapsed() > every) {
            let slot = self.slots.entry(key.clone()).or_insert_with(|| (Instant::now(), Arc::default()));
            slot.0 = Instant::now();
            let out = slot.1.clone();
            if !cfg!(test) {
                std::thread::spawn(move || *out.lock().unwrap() = Some(load()));
            }
        }
        self.slots.get(key)?.1.lock().unwrap().clone()
    }

    pub fn forget(&mut self, key: &K) {
        self.slots.remove(key);
    }
}

fn read(folder: &Path) -> Option<Repo> {
    let status = run(folder, "git", &["status", "--porcelain=v1", "--branch"])?;
    let mut lines = status.lines();
    let head = lines.next().unwrap_or_default().trim_start_matches("## ");
    let branch = head.split("...").next().unwrap_or_default().trim_start_matches("No commits yet on ").to_string();
    let dirs = run(folder, "git", &["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"]).unwrap_or_default();
    let dirs: Vec<&str> = dirs.lines().collect();
    let main_root = match dirs[..] {
        _ if crate::remote::split(folder).is_some() => None,
        [own, common] if Path::new(own) != Path::new(common) => Path::new(common).parent().map(Path::to_path_buf),
        _ => None,
    };
    let main_branch = run(folder, "git", &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).map_or("main".into(), |r| r.trim_start_matches("origin/").to_string());
    let fields = "number,url,state,statusCheckRollup,isDraft,mergeable,mergeStateStatus,reviewDecision,headRefName,headRefOid";
    let pr = run(folder, "gh", &["pr", "view", "--json", fields]).and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| pr(&v));
    Some(Repo { branch, main_branch, changed: lines.count(), main_root, pr })
}

pub fn pr(v: &Value) -> Option<Pr> {
    let checks = v["statusCheckRollup"].as_array().map_or(&[][..], Vec::as_slice);
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let failing = checks.iter().filter(|c| failed(c)).map(|c| (c["name"].as_str().or(c["context"].as_str()).unwrap_or("a check").to_string(), c["detailsUrl"].as_str().or(c["targetUrl"].as_str()).unwrap_or_default().to_string())).collect();
    let (draft, mergeable, merge_state, review, head, sha) = (v["isDraft"] == true, text("mergeable"), text("mergeStateStatus"), text("reviewDecision"), text("headRefName"), text("headRefOid"));
    Some(Pr { number: v["number"].as_u64()?, url: text("url"), open: v["state"] == "OPEN", ci: ci(checks), draft, mergeable, merge_state, review, head, sha, failing })
}

fn word(c: &Value, k: &str) -> String {
    c[k].as_str().unwrap_or_default().to_uppercase()
}

fn failed(c: &Value) -> bool {
    ["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"].iter().any(|w| word(c, "conclusion") == *w || word(c, "state") == *w)
}

pub fn ci(checks: &[Value]) -> Option<Ci> {
    let waiting = |c: &Value| if c.get("state").is_some_and(|s| !s.is_null()) { ["PENDING", "EXPECTED"].contains(&word(c, "state").as_str()) } else { word(c, "status") != "COMPLETED" };
    match checks {
        [] => None,
        c if c.iter().any(failed) => Some(Ci::Failing),
        c if c.iter().any(waiting) => Some(Ci::Pending),
        _ => Some(Ci::Passing),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub root: PathBuf,
    pub path: PathBuf,
    pub branch: String,
    pub at: u64,
    pub changed: Option<usize>,
    pub locked: bool,
    pub lock: String,
    pub gone: bool,
}

pub fn linked_trees(text: &str) -> Vec<Tree> {
    let text = text.replace("\r\n", "\n");
    let mut blocks = text.split("\n\n").filter_map(|b| b.trim_start().strip_prefix("worktree "));
    let place = |b: &str| PathBuf::from(b.lines().next().unwrap_or_default().replace('/', MAIN_SEPARATOR_STR));
    let Some(root) = blocks.next().map(place) else { return Vec::new() };
    let tree = |b: &str| {
        let mut t = Tree { root: root.clone(), path: place(b), branch: "detached".into(), ..Tree::default() };
        for line in b.lines().skip(1) {
            match line.split_once(' ').unwrap_or((line, "")) {
                ("branch", name) => t.branch = name.trim_start_matches("refs/heads/").into(),
                ("locked", why) => (t.locked, t.lock) = (true, why.into()),
                ("prunable", _) => t.gone = true,
                _ => {}
            }
        }
        t
    };
    blocks.map(tree).collect()
}

pub fn changes(status: &str) -> Vec<&str> {
    let (mut out, mut parts) = (Vec::new(), status.split('\0'));
    while let Some(p) = parts.next() {
        let Some((kind, path)) = p.split_at_checked(3) else { continue };
        out.push(path);
        if kind.starts_with(['R', 'C']) {
            parts.next();
        }
    }
    out
}

pub fn look_at_tree(t: &mut Tree) {
    let time = |p: &Path| std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs());
    let status = output(&t.path, "git", &["--no-optional-locks", "status", "--porcelain=v1", "-z"]).ok();
    let files = status.as_deref().map(changes);
    let commit = run(&t.path, "git", &["log", "-1", "--format=%ct"]).and_then(|s| s.parse().ok());
    t.at = files.iter().flatten().take(200).filter_map(|f| time(&t.path.join(f))).chain(commit).max().unwrap_or(0);
    t.changed = files.map(|f| f.len());
}

pub fn remove_worktree(main_root: &Path, folder: &Path) -> Result<(), String> {
    output(main_root, "git", &["worktree", "remove", &folder.to_string_lossy()]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn linked_worktrees_are_read_without_the_main_one() {
        let text = "worktree /work/api\nHEAD 1a\nbranch refs/heads/main\n\nworktree /work/api/.claude/worktrees/fix it\nHEAD 2b\nbranch refs/heads/feat/fix\nlocked by hand\n\nworktree /work/old\nHEAD 3c\ndetached\nprunable gitdir file points to non-existent location\n\n";
        let trees = linked_trees(text);
        assert_eq!(trees.iter().map(|t| (t.path.clone(), t.branch.as_str(), t.locked, t.gone)).collect::<Vec<_>>(), [(["", "work", "api", ".claude", "worktrees", "fix it"].join(MAIN_SEPARATOR_STR).into(), "feat/fix", true, false), (["", "work", "old"].join(MAIN_SEPARATOR_STR).into(), "detached", false, true)]);
        assert!(trees.iter().all(|t| t.root == Path::new(&["", "work", "api"].join(MAIN_SEPARATOR_STR))));
        assert!(linked_trees("").is_empty() && linked_trees("worktree /work/api\nbare\n\n").is_empty());
        assert_eq!(changes(" M src/a b.rs\0R  new.rs\0old.rs\0?? é.txt\0"), ["src/a b.rs", "new.rs", "é.txt"]);
    }

    #[test]
    fn unified_diffs_parse_into_files_and_hunks() {
        let text = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,3 +3,4 @@ fn x\n keep\n--- old dashes\n+new\n+++ two\n \n\\ No newline at end of file\ndiff --git a/gone.txt b/gone.txt\n--- a/gone.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\ndiff --git a/pic.png b/pic.png\nBinary files a/pic.png and b/pic.png differ\n";
        let files = parse_unified(text);
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["src/a.rs", "gone.txt", "pic.png"]);
        let h = &files[0].1[0];
        assert_eq!((h.old_start, h.new_start), (3, 3));
        assert_eq!(h.lines, [" keep", "--- old dashes", "+new", "+++ two", " "], "lines inside a hunk are never read as headers");
        assert_eq!((files[1].1[0].old_start, files[1].1[0].new_start, files[1].1[0].lines.len()), (1, 0, 1));
        assert!(files[2].1.is_empty());
    }

    #[test]
    fn check_rollups_become_one_ci_state() {
        let run = |status: &str, conclusion: &str| json!({"__typename": "CheckRun", "status": status, "conclusion": conclusion});
        let ctx = |state: &str| json!({"__typename": "StatusContext", "state": state});
        assert_eq!(ci(&[]), None);
        assert_eq!(ci(&[run("COMPLETED", "SUCCESS"), ctx("SUCCESS")]), Some(Ci::Passing));
        assert_eq!(ci(&[run("IN_PROGRESS", ""), run("COMPLETED", "SUCCESS")]), Some(Ci::Pending));
        assert_eq!(ci(&[run("IN_PROGRESS", ""), run("COMPLETED", "FAILURE")]), Some(Ci::Failing), "a failure wins over a running check");
        assert_eq!(ci(&[ctx("PENDING")]), Some(Ci::Pending));
        let p = pr(&json!({"number": 12, "url": "u", "state": "OPEN", "statusCheckRollup": [ctx("ERROR")]})).unwrap();
        assert_eq!((p.number, p.open, p.ci), (12, true, Some(Ci::Failing)));
        let run = json!({"name": "test", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "https://github.com/o/r/actions/runs/7/job/8"});
        let p = pr(&json!({"number": 3, "state": "OPEN", "isDraft": true, "headRefName": "feat", "headRefOid": "abc", "mergeable": "MERGEABLE", "statusCheckRollup": [run, {"context": "ci/lint", "state": "ERROR"}, ctx("SUCCESS")]})).unwrap();
        assert_eq!(p.failing, [("test".to_string(), "https://github.com/o/r/actions/runs/7/job/8".to_string()), ("ci/lint".into(), String::new())], "failing checks keep their name and log link");
        assert_eq!((p.draft, p.head.as_str(), p.sha.as_str(), p.mergeable.as_str()), (true, "feat", "abc", "MERGEABLE"));
    }
}
