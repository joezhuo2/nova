use crate::util::lock;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MANAGED: &str = "C:\\Program Files\\ClaudeCode\\CLAUDE.md";
const MOST_FILES: usize = 200;
const MOST_IMPORTS: usize = 20;
const MOST_DEPTH: usize = 6;
const MAX_BYTES: u64 = 1 << 20;
const SLUG_MAX: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Managed,
    Level,
    Note,
    Import,
    Nova(bool),
    Made(crate::instructions::Made),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub exists: bool,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub title: &'static str,
    pub about: &'static str,
    pub files: Vec<Entry>,
    pub new_in: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Roots {
    pub home: PathBuf,
    pub project: Option<PathBuf>,
    pub managed: PathBuf,
    pub name: Option<String>,
    pub demo: bool,
    pub nova: Option<crate::instructions::Nova>,
}

impl Roots {
    pub fn with_nova(self, on: Option<&[String]>) -> Roots {
        let places = match () {
            _ if cfg!(test) => Some((self.home.join("nova"), self.home.clone())),
            _ if self.demo => self.home.parent().and_then(|u| Some((u.parent()?.to_path_buf(), u.to_path_buf()))),
            _ => crate::config::dir().zip(std::env::home_dir()),
        };
        let nova = on.zip(places).map(|(on, (dir, user))| crate::instructions::Nova { dir, user, on: on.to_vec() });
        Roots { nova, ..self }
    }
}

#[derive(Default)]
pub struct Hub {
    pub want: Option<Roots>,
    pub found: Option<Vec<Group>>,
    busy: bool,
}

pub type Shared = Arc<Mutex<Hub>>;

pub fn roots(env: &[(String, String)], folder: Option<&Path>, demo: bool) -> Option<Roots> {
    let var = |k: &str| env.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.clone()).filter(|v| !v.trim().is_empty());
    // shortcut: a remote folder shows only this computer's memory, read the remote's files over ssh when someone needs them
    let project = folder.filter(|f| crate::config::folder_name(f).is_some() && crate::remote::split(f).is_none()).map(Path::to_path_buf);
    if demo {
        let base = crate::config::own_file("demo")?;
        let project = project.and_then(|p| Some(base.join(p.file_name()?)));
        return Some(Roots { home: base.join("memory-home").join(".claude"), project, managed: base.join("memory-managed").join("CLAUDE.md"), name: None, demo: true, nova: None });
    }
    let config = var("CLAUDE_CONFIG_DIR");
    let home = match &config {
        _ if cfg!(test) => std::env::temp_dir().join(format!("nova-memory-home-{}", std::process::id())),
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()?.join(".claude"),
    };
    let name = var("CLAUDE_CODE_PROJECT_DIR_NAME").filter(|n| config.is_some() && !n.contains(['/', '\\', ':']) && n != "." && n != "..");
    Some(Roots { home, project, managed: MANAGED.into(), name, demo: false, nova: None })
}

// The CLI turns every UTF-16 unit that is not an ASCII letter or digit into a dash.
pub fn slug(path: &Path) -> String {
    path.to_string_lossy().encode_utf16().map(|u| char::from_u32(u as u32).filter(char::is_ascii_alphanumeric).unwrap_or('-')).collect()
}

pub fn repo_root(folder: &Path) -> PathBuf {
    for dir in folder.ancestors() {
        let git = dir.join(".git");
        if git.is_dir() {
            return dir.to_path_buf();
        }
        if git.is_file() {
            // a linked worktree's gitdir is <main>/.git/worktrees/<name>, and every worktree shares the main one's memory
            let linked = gitdir(&git).filter(|g| points_back(g, &git));
            return linked.as_deref().and_then(|g| g.parent().filter(|w| w.ends_with("worktrees"))?.parent()?.parent().map(Path::to_path_buf)).unwrap_or_else(|| dir.to_path_buf());
        }
    }
    folder.to_path_buf()
}

pub fn gitdir(dot: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dot).ok()?;
    let to = near(dot.parent()?, text.trim().strip_prefix("gitdir:")?)?;
    match std::fs::read_to_string(to.join("commondir")) {
        Ok(common) => near(&to, &common).map(|_| to),
        Err(_) => Some(to),
    }
}

fn near(from: &Path, to: &str) -> Option<PathBuf> {
    let path = from.join(to.trim());
    let far = crate::ui::media::far(&path.to_string_lossy(), from) && path.components().next() != from.components().next();
    (!far).then_some(path)
}

fn points_back(gitdir: &Path, dot: &Path) -> bool {
    let back = std::fs::read_to_string(gitdir.join("gitdir")).ok().and_then(|t| near(gitdir, &t)?.canonicalize().ok());
    back.is_some() && back == dot.canonicalize().ok()
}

pub fn auto_dir(r: &Roots, project: &Path) -> PathBuf {
    let settings = [r.managed.with_file_name("managed-settings.json"), project.join(".claude").join("settings.local.json"), project.join(".claude").join("settings.json"), r.home.join("settings.json")];
    // the CLI takes only an absolute path or one that starts with ~/
    let set = settings.iter().find_map(|f| {
        let d = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(f).ok()?).ok()?["autoMemoryDirectory"].as_str()?.trim().to_string();
        match d.strip_prefix("~/").or(d.strip_prefix("~\\")) {
            Some(rest) => Some(std::env::home_dir()?.join(rest)),
            None => Some(PathBuf::from(d)).filter(|p| p.is_absolute()),
        }
    });
    if let Some(d) = set {
        return d;
    }
    let projects = r.home.join("projects");
    let name = match &r.name {
        Some(n) => n.clone(),
        None => {
            let full = slug(&repo_root(project));
            // shortcut: the CLI ends a long name with a hash Nova cannot work out, so this finds the folder that starts the same; a first note there goes to the short name
            let head = full.get(..SLUG_MAX).map(|h| format!("{h}-"));
            head.and_then(|h| std::fs::read_dir(&projects).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.starts_with(&h))).unwrap_or(full)
        }
    };
    projects.join(name).join("memory")
}

fn markdown(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut list: Vec<PathBuf> = list.flatten().map(|e| e.path()).collect();
    list.sort();
    for p in list {
        if out.len() >= MOST_FILES {
            return;
        }
        if p.is_dir() {
            if depth > 0 {
                markdown(&p, depth - 1, out);
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
            out.push(p);
        }
    }
}

pub fn imports(text: &str, file: &Path) -> Vec<PathBuf> {
    let base = file.parent().unwrap_or(Path::new(""));
    let (mut fenced, mut found) = (false, Vec::new());
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        for word in line.split_whitespace().filter(|w| !fenced && !w.contains('`')) {
            let Some(rel) = word.strip_prefix('@').filter(|r| !r.is_empty()) else { continue };
            let path = match rel.strip_prefix("~/").or(rel.strip_prefix("~\\")) {
                Some(r) => match std::env::home_dir() {
                    Some(h) => h.join(r),
                    None => continue,
                },
                None => base.join(rel),
            };
            if crate::ui::media::far(&path.to_string_lossy(), base) {
                continue;
            }
            if found.len() < MOST_IMPORTS && path != file && !found.contains(&path) && path.is_file() {
                found.push(path);
            }
        }
    }
    found
}

pub fn scan(r: &Roots) -> Vec<Group> {
    if r.demo {
        seed(r);
    }
    let entry = |path: PathBuf, name: String, kind| Entry { exists: path.is_file(), path, name, kind };
    let notes = |dir: &Path, depth| {
        let mut found = Vec::new();
        markdown(dir, depth, &mut found);
        found.into_iter().map(|f| entry(f.clone(), f.strip_prefix(dir).unwrap_or(&f).display().to_string(), Kind::Note)).collect::<Vec<_>>()
    };
    let rules = r.home.join("rules");
    let mut groups = vec![
        Group { title: "Organization", about: "Set by your IT team for every session on this PC; read-only", files: vec![entry(r.managed.clone(), "CLAUDE.md".into(), Kind::Managed)], new_in: None },
        Group { title: "User", about: "Loaded in every session, in every folder", files: vec![entry(r.home.join("CLAUDE.md"), "CLAUDE.md".into(), Kind::Level)], new_in: None },
        Group { title: "User rules", about: "Loaded in every session; a rule with paths: loads only for files that match", files: notes(&rules, MOST_DEPTH), new_in: Some(rules) },
    ];
    if let Some(p) = &r.project {
        // the demo stays inside its own folder so no real CLAUDE.md above the private APPDATA shows
        let demo_base = r.home.parent().and_then(Path::parent).filter(|_| r.demo);
        let mut above: Vec<&Path> = p.ancestors().skip(1).filter(|d| d.parent().is_some() && demo_base.is_none_or(|b| d.starts_with(b))).collect();
        above.reverse();
        let parents: Vec<Entry> = above
            .iter()
            .flat_map(|d| ["CLAUDE.md", "CLAUDE.local.md"].map(|n| (d.join(n), n, d.file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned()))))
            .filter(|(f, ..)| f.is_file())
            .map(|(f, n, d)| entry(f, format!("{d}{}{n}", std::path::MAIN_SEPARATOR), Kind::Level))
            .collect();
        if !parents.is_empty() {
            groups.push(Group { title: "Parent folders", about: "CLAUDE.md files in the folders above the project, loaded at launch", files: parents, new_in: None });
        }
        let mut shared = vec![entry(p.join("CLAUDE.md"), "CLAUDE.md".into(), Kind::Level), entry(p.join(".claude").join("CLAUDE.md"), format!(".claude{}CLAUDE.md", std::path::MAIN_SEPARATOR), Kind::Level)];
        shared.extend(Some(p.join("AGENTS.md")).filter(|a| a.is_file()).map(|a| entry(a, "AGENTS.md".into(), Kind::Level)));
        let rules = p.join(".claude").join("rules");
        groups.push(Group { title: "Project", about: "Shared with your team through git, loaded at launch; AGENTS.md only when there is no CLAUDE.md", files: shared, new_in: None });
        groups.push(Group { title: "Project rules", about: if cfg!(windows) { ".claude\\rules, loaded at launch; a rule with paths: loads only for files that match" } else { ".claude/rules, loaded at launch; a rule with paths: loads only for files that match" }, files: notes(&rules, MOST_DEPTH), new_in: Some(rules) });
        groups.push(Group { title: "Local", about: "Only for you in this project; keep it out of git", files: vec![entry(p.join("CLAUDE.local.md"), "CLAUDE.local.md".into(), Kind::Level)], new_in: None });
        let dir = auto_dir(r, p);
        let index = dir.join("MEMORY.md");
        let mut auto = vec![entry(index.clone(), "MEMORY.md".into(), Kind::Note)];
        auto.extend(notes(&dir, 0).into_iter().filter(|n| !n.name.eq_ignore_ascii_case("MEMORY.md")));
        groups.push(Group { title: "Auto memory", about: "Claude's own notes: the first 200 lines of MEMORY.md load at launch, the other notes when Claude needs them", files: auto, new_in: Some(dir) });
    }
    for (l, title) in crate::instructions::levels(r).iter().zip(["User", "Project"]) {
        let Some(g) = groups.iter_mut().find(|g| g.title == title) else { continue };
        let name = |p: &Path| p.strip_prefix(&l.base).unwrap_or(p).display().to_string();
        let made = l.nova.is_file();
        let fed: Vec<Entry> = if made {
            crate::instructions::status(l).into_iter().map(|(t, m)| Entry { exists: m != crate::instructions::Made::Missing, path: t.path.clone(), name: name(&t.path), kind: Kind::Made(m) }).collect()
        } else {
            l.targets.iter().filter(|t| t.on && t.path.is_file() && !g.files.iter().any(|f| f.path == t.path)).map(|t| entry(t.path.clone(), name(&t.path), Kind::Level)).collect()
        };
        let adoptable = !made && l.targets.iter().any(|t| t.on && t.path.is_file());
        let mut rest = std::mem::take(&mut g.files);
        rest.retain(|f| !(made && l.targets.iter().any(|t| t.on && t.path == f.path)));
        let (first, last) = if made { (fed, rest) } else { (rest, fed) };
        g.files = std::iter::once(entry(l.nova.clone(), crate::instructions::FILE.into(), Kind::Nova(adoptable))).chain(first).chain(last).collect();
    }
    for g in &mut groups {
        for f in std::mem::take(&mut g.files) {
            let small = !matches!(f.kind, Kind::Nova(_)) && std::fs::metadata(&f.path).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
            let found = if small { std::fs::read_to_string(&f.path).map(|t| imports(&t, &f.path)).unwrap_or_default() } else { Vec::new() };
            let base = f.path.parent().map(Path::to_path_buf).unwrap_or_default();
            g.files.push(f);
            g.files.extend(found.into_iter().map(|i| Entry { name: format!("@{}", i.strip_prefix(&base).unwrap_or(&i).display()), path: i, exists: true, kind: Kind::Import }));
        }
    }
    groups
}

pub fn refresh(hub: &Shared, roots: Roots) {
    {
        let mut h = lock(hub);
        if h.want.as_ref() != Some(&roots) {
            (h.found, h.busy) = (None, false);
        } else if h.busy {
            return;
        }
        (h.want, h.busy) = (Some(roots.clone()), true);
    }
    let hub = hub.clone();
    let job = move || {
        let found = scan(&roots);
        let mut h = lock(&hub);
        if h.want.as_ref() == Some(&roots) {
            (h.found, h.busy) = (Some(found), false);
        }
    };
    if cfg!(test) {
        job();
    } else {
        std::thread::spawn(job);
    }
}

pub fn note_name(typed: &str) -> Option<String> {
    let t = typed.trim();
    let cut = t.len().saturating_sub(3);
    let stem = match t.get(cut..) {
        Some(e) if e.eq_ignore_ascii_case(".md") => &t[..cut],
        _ => t,
    }
    .trim_end();
    let bad = stem.is_empty() || stem.len() > 100 || stem.starts_with('.') || stem.ends_with('.') || stem.contains("..") || stem.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    let device = ["CON", "PRN", "AUX", "NUL"].iter().any(|d| stem.eq_ignore_ascii_case(d)) || (stem.len() == 4 && stem.get(..3).is_some_and(|h| h.eq_ignore_ascii_case("COM") || h.eq_ignore_ascii_case("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    (!bad && !device).then(|| format!("{stem}.md"))
}

pub fn create(path: &Path, text: &str) -> Result<(), String> {
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::File::options().write(true).create_new(true).open(path));
    made.and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes())).map_err(|e| e.to_string())
}

fn seed(r: &Roots) {
    let write = |path: PathBuf, text: &str| {
        _ = path.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(path, text);
    };
    if !r.home.exists() {
        write(r.managed.clone(), "# Acme engineering\n\n- Never commit secrets or keys\n- Every change goes through a pull request\n");
        write(r.home.join("CLAUDE.md"), "# How I work\n\n- Plain words and short replies\n- Run the tests before you say a task is done\n\n@style.md\n");
        write(r.home.join("style.md"), "# Style\n\n- Sentence case in every label\n- No exclamation marks\n");
        write(r.home.join("rules").join("rust.md"), "---\npaths:\n  - \"**/*.rs\"\n---\n\n# Rust\n\n- cargo clippy must pass with no warnings\n");
    }
    let Some(p) = &r.project else { return };
    let dir = auto_dir(r, p);
    if dir.exists() {
        return;
    }
    if let Some(above) = p.parent() {
        write(above.join("CLAUDE.md"), "# Every project here\n\n- Keep changes small\n");
    }
    let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    write(p.join("CLAUDE.md"), &format!("# {name}\n\nBuild with `cargo build`, test with `cargo test`.\n\n@docs/architecture.md\n"));
    write(p.join("docs").join("architecture.md"), "# Architecture\n\n- `src/limits.rs`: token buckets, one per API key\n- `src/middleware.rs`: answers 429 with Retry-After\n");
    write(p.join(".claude").join("rules").join("api.md"), "# API\n\n- Every endpoint returns JSON errors with a `code` field\n");
    write(dir.join("MEMORY.md"), "- [Rate limits](rate-limits.md): per-key token buckets, 429 with Retry-After\n- [Test runs](test-runs.md): the checkout test waits for the payment mock\n");
    write(dir.join("rate-limits.md"), "---\nname: Rate limits\ndescription: How the API limits requests\ntype: project\n---\n\nEach key gets a bucket that refills once a second.\n");
    write(dir.join("test-runs.md"), "---\nname: Test runs\ndescription: Flaky test causes\ntype: project\n---\n\nThe checkout test raced the payment mock; it now waits for it.\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-memory-{}-{name}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn every_memory_level_is_found_with_missing_files_marked_and_imports_under_their_file() {
        let dir = temp("levels");
        let (home, root) = (dir.join("home").join(".claude"), dir.join("code"));
        let project = root.join("api");
        put(home.join("CLAUDE.md"), "# Me\n\n@extra.md and @gone.md\n```\n@fenced.md\n```\n");
        put(home.join("extra.md"), "x");
        put(home.join("fenced.md"), "x");
        put(home.join("rules").join("a.md"), "x");
        put(root.join("CLAUDE.md"), "above");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        put(project.join("CLAUDE.md"), "# Api");
        put(project.join(".claude").join("rules").join("web").join("b.md"), "x");
        let auto = home.join("projects").join(slug(&project)).join("memory");
        put(auto.join("MEMORY.md"), "- [Topic](topic.md)");
        put(auto.join("topic.md"), "x");
        let r = Roots { home: home.clone(), project: Some(project.clone()), managed: dir.join("managed").join("CLAUDE.md"), name: None, demo: false, nova: None };
        let groups = scan(&r);
        let titles: Vec<&str> = groups.iter().map(|g| g.title).collect();
        assert_eq!(titles, ["Organization", "User", "User rules", "Parent folders", "Project", "Project rules", "Local", "Auto memory"]);
        let names = |t: &str| groups.iter().find(|g| g.title == t).unwrap().files.iter().map(|f| (f.name.clone(), f.exists, f.kind)).collect::<Vec<_>>();
        assert_eq!(names("Organization"), [("CLAUDE.md".into(), false, Kind::Managed)]);
        assert_eq!(names("User"), [("CLAUDE.md".into(), true, Kind::Level), ("@extra.md".into(), true, Kind::Import)], "only imports that are regular files and outside code fences");
        assert_eq!(names("User rules"), [("a.md".into(), true, Kind::Note)]);
        assert!(names("Parent folders").contains(&(format!("code{}CLAUDE.md", std::path::MAIN_SEPARATOR), true, Kind::Level)));
        assert_eq!(names("Project"), [("CLAUDE.md".into(), true, Kind::Level), (format!(".claude{}CLAUDE.md", std::path::MAIN_SEPARATOR), false, Kind::Level)]);
        assert_eq!(names("Project rules"), [(format!("web{}b.md", std::path::MAIN_SEPARATOR), true, Kind::Note)], "rules are found in subfolders");
        assert_eq!(names("Local"), [("CLAUDE.local.md".into(), false, Kind::Level)]);
        assert_eq!(names("Auto memory"), [("MEMORY.md".into(), true, Kind::Note), ("topic.md".into(), true, Kind::Note)]);
        let worktree = dir.join("wt");
        put(worktree.join(".git"), &format!("gitdir: {}\n", project.join(".git").join("worktrees").join("wt").display()));
        assert_ne!(auto_dir(&r, &worktree.join("src")), auto, "a folder that only says it is a worktree of the project gets nothing of it");
        put(project.join(".git").join("worktrees").join("wt").join("gitdir"), &format!("{}\n", worktree.join(".git").display()));
        assert_eq!(auto_dir(&r, &worktree.join("src")), auto, "worktrees and subfolders share the repository's auto memory");
        put(project.join(".claude").join("settings.json"), &format!("{{\"autoMemoryDirectory\": {:?}}}", dir.join("elsewhere").display().to_string()));
        assert_eq!(auto_dir(&r, &project), dir.join("elsewhere"), "autoMemoryDirectory moves it");
        put(project.join(".claude").join("settings.local.json"), "{\"autoMemoryDirectory\": \"notes\"}");
        assert_eq!(auto_dir(&r, &project), dir.join("elsewhere"), "a relative autoMemoryDirectory is ignored, as the CLI does");
        assert!(scan(&Roots { project: None, ..r }).iter().all(|g| ["Organization", "User", "User rules"].contains(&g.title)), "no project, no project levels");
        assert_eq!(slug(Path::new("C:\\Users\\Joe\\.claude-mem\\a b")), "C--Users-Joe--claude-mem-a-b");
        let scratch = std::env::temp_dir().join("nova").join("scratch").join("1-2");
        assert!(roots(&[], Some(&scratch), false).is_some_and(|r| r.project.is_none()), "the scratch folder has no project memory");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_note_name_is_a_plain_file_name_that_ends_in_md() {
        assert_eq!(note_name(" testing ").as_deref(), Some("testing.md"));
        assert_eq!(note_name("api design.MD").as_deref(), Some("api design.md"));
        for bad in ["", ".md", "../x", "a/b", "a\\b", "C:x", "a..b", ".hidden", "nul", "COM1", "x?", "a\tb"] {
            assert_eq!(note_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn create_makes_the_folders_and_never_overwrites() {
        let dir = temp("create");
        let path = dir.join("projects").join("p").join("memory").join("MEMORY.md");
        assert_eq!(create(&path, "# a\n"), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# a\n");
        assert!(create(&path, "other").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# a\n");
        _ = std::fs::remove_dir_all(&dir);
    }
}
