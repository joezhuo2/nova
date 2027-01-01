use super::*;
use crate::joint::{Crew, overlap, sweep};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    run(dir, args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

fn commit(dir: &Path, file: &str, text: &str) -> String {
    put(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", &format!("Change {file}")]);
    git(dir, &["rev-parse", "HEAD"])
}

fn repo() -> (Scratch, PathBuf) {
    let base = std::env::temp_dir().join(format!("nova-joint-{}", crate::agents::driver::uuid()));
    std::fs::create_dir_all(base.join("repo")).unwrap();
    git(&base.join("repo"), &["init", "-q", "-b", "main"]);
    let root: PathBuf = Path::new(&git(&base.join("repo"), &["rev-parse", "--show-toplevel"])).components().collect();
    let base = Scratch(root.parent().unwrap().into());
    for (k, v) in [("user.name", "Test"), ("user.email", "test@localhost"), ("commit.gpgSign", "false"), ("core.autocrlf", "false")] {
        git(&root, &["config", k, v]);
    }
    commit(&root, "a.rs", "fn one() {\n    1;\n}\n\nfn two() {\n    2;\n}\n");
    commit(&root, ".gitignore", "target\n");
    (base, root)
}

fn thread(root: &Path, title: &str) -> PathBuf {
    let path = plan(root, title).unwrap();
    grow(&path).unwrap();
    path
}

fn ask(root: &Path, path: &Path) -> Ask {
    Ask { root: root.into(), path: path.into(), title: "T".into(), held: None }
}

fn kept(root: &Path, path: &Path) -> String {
    verify(&ask(root, path)).keep.unwrap_or_default()
}

#[test]
fn a_worktree_is_made_where_claude_puts_them_and_belongs_to_the_project() {
    let (_base, root) = repo();
    let path = thread(&root, "Fix the Login page, please!");
    assert!(path.parent() == Some(trees(&root).as_path()) && name(&path).starts_with("nova-fix-the-login-page-please-"), "{}", path.display());
    assert_eq!(git(&path, &["branch", "--show-current"]), format!("worktree-{}", name(&path)));
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), git(&root, &["rev-parse", "HEAD"]));
    assert_eq!(crate::config::home_of(&path), root, "listed under the project's folder");
    assert_eq!(git(&root, &["status", "--porcelain"]), "", "the user's checkout stays clean");
    grow(&path).unwrap();
    assert!(plan(&root.join("none"), "x").is_none() && plan(Path::new("ssh://a@b/srv"), "x").is_none());
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q"]);
    assert!(plan(&empty, "x").is_none(), "a repository without a commit has nothing to branch from");
    assert!(joined_at(&root, "app") != joined_at(&root, "App!") && joined_at(&root, "\u{65e5}\u{672c}") != joined_at(&root, "\u{4e2d}\u{56fd}"));
    assert_eq!((slug("  ??? "), slug("Ünï code")), ("chat".into(), "n-code".into()));
}

#[test]
fn finished_threads_are_joined_and_a_conflict_is_undone() {
    let (_base, root) = repo();
    let (one, two, three) = (thread(&root, "One"), thread(&root, "Two"), thread(&root, "Three"));
    commit(&one, "a.rs", "fn one() {\n    10;\n}\n\nfn two() {\n    2;\n}\n");
    commit(&two, "a.rs", "fn one() {\n    20;\n}\n\nfn two() {\n    2;\n}\n");
    commit(&three, "b.rs", "fn b() {}\n");
    put(&three, "loose.txt", "x");
    let main = git(&root, &["rev-parse", "HEAD"]);
    let part = |t: &str, f: &Path| Part { title: t.into(), folder: f.into() };
    let parts = [part("One", &one), part("Two", &two), part("Three", &three), part("Here", &root)];
    let mut asked = 0;
    let test = if cfg!(windows) { "echo ran& echo x>a.rs& echo x>made.txt& exit /b 3" } else { "echo ran; echo x>a.rs; echo x>made.txt; exit 3" };
    let done = join(&root, &root, "My App", &parts, Some(test), || asked += 1).unwrap();
    assert_eq!((done.joined.len(), done.conflicts.len(), asked), (2, 1, 1), "{done:?}");
    assert!(done.conflicts[0].0.starts_with("Two @") && done.conflicts[0].1 == ["a.rs"]);
    assert!(done.left.iter().any(|l| l.0 == "Three" && l.1.contains("loose.txt")) && done.left.iter().any(|l| l.0 == "Here"), "{done:?}");
    let (ok, _, text) = done.test.clone().unwrap();
    assert!(!ok && text.contains("ran") && done.told().contains("FAILED"));
    let at = joined_at(&root, "My App");
    assert_eq!((git(&at, &["status", "--porcelain"]), run(&at, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_err()), (String::new(), true), "clean after the undone merge and the test");
    assert!(std::fs::read_to_string(at.join("a.rs")).unwrap().contains("10;") && at.join("b.rs").exists());
    assert_eq!((git(&root, &["rev-parse", "HEAD"]), git(&root, &["status", "--porcelain"]), git(&root, &["branch", "--show-current"])), (main, String::new(), "main".into()), "the user's checkout and main are untouched");
    let again = join(&root, &root, "My App", &parts, None, || panic!("no test, no place in the queue")).unwrap();
    assert_eq!((again.had.len(), again.joined.len(), &again.head), (2, 0, &done.head));
    let fewer = join(&root, &root, "My App", &parts[..1], None, || ()).unwrap();
    assert_eq!((fewer.joined.len(), at.join("b.rs").exists()), (1, false), "a thread that is no longer asked for is out of it");
    commit(&root, "c.rs", "fn c() {}\n");
    let moved = join(&root, &root, "My App", &parts[..1], None, || ()).unwrap();
    assert_eq!((moved.joined.len(), moved.more.len(), at.join("c.rs").exists()), (1, 0, true), "what the project's folder has now is tested too");
    commit(&at, "fix.rs", "by hand\n");
    commit(&root, "d.rs", "fn d() {}\n");
    let fixed = join(&root, &root, "My App", &parts[2..3], None, || ()).unwrap();
    assert!(at.join("fix.rs").exists() && at.join("d.rs").exists() && at.join("b.rs").exists(), "a commit made there stays");
    assert!(fixed.more.len() == 2 && fixed.more.iter().any(|m| m.starts_with("Change fix.rs")) && fixed.more.iter().any(|m| m.starts_with("One")) && fixed.told().contains("Also in it"), "{fixed:?}");
    put(&at, "a.rs", "by hand");
    assert!(join(&root, &root, "My App", &parts[..1], None, || ()).unwrap_err().contains("uncommitted"));
    assert_eq!(std::fs::read_to_string(at.join("a.rs")).unwrap(), "by hand");
}

#[test]
fn a_folder_in_the_combined_branchs_place_is_never_touched() {
    let (_base, root) = repo();
    let at = joined_at(&root, "App");
    put(&at, "mine.txt", "keep");
    assert!(join(&root, &root, "App", &[], None, || ()).unwrap_err().contains("nothing was touched"));
    assert_eq!(std::fs::read_to_string(at.join("mine.txt")).unwrap(), "keep");
}

#[test]
fn merged_squashed_and_picked_work_can_go_and_the_rest_stays() {
    let (_base, root) = repo();
    let made: Vec<PathBuf> = ["merged", "squashed", "picked", "open", "dirty", "new file"].iter().map(|t| thread(&root, t)).collect();
    let [merged, squashed, picked, open, dirty, fresh] = &made[..] else { unreachable!() };
    let branch = |p: &Path| branch_of(p);
    commit(merged, "m.rs", "m\n");
    git(&root, &["merge", "-q", "--no-ff", "-m", "Merge", &branch(merged)]);
    commit(squashed, "s.rs", "s\n");
    commit(squashed, "s.rs", "s\nt\n");
    git(&root, &["merge", "-q", "--squash", &branch(squashed)]);
    git(&root, &["commit", "-q", "-m", "Squashed"]);
    commit(&root, "s.rs", "s\nt\nlater\n");
    let undone = thread(&root, "undone");
    let back = commit(&undone, "u.rs", "u\n");
    commit(&root, "away.rs", "a\n");
    git(&root, &["cherry-pick", &back]);
    assert_eq!(kept(&root, &undone), "");
    git(&root, &["revert", "--no-edit", "HEAD"]);
    assert!(kept(&root, &undone).contains("not merged"), "work that main took back is not merged");
    let sha = commit(picked, "p.rs", "p\n");
    git(&root, &["cherry-pick", &sha]);
    commit(open, "o.rs", "o\n");
    put(dirty, "a.rs", "changed\n");
    put(fresh, "note.txt", "x");
    for p in [merged, squashed, picked] {
        assert_eq!(kept(&root, p), "", "{}", p.display());
    }
    assert!(kept(&root, open).starts_with("1 commit is not merged into main"), "{}", kept(&root, open));
    assert_eq!((kept(&root, dirty).as_str(), kept(&root, fresh).as_str()), ("not committed: a.rs", "not committed: note.txt"));
    assert_eq!(verify(&Ask { held: Some("busy".into()), ..ask(&root, merged) }).keep.as_deref(), Some("busy"));
    let outside = root.parent().unwrap().join("other");
    git(&root, &["worktree", "add", "-q", "-b", "other", &outside.to_string_lossy()]);
    assert!(kept(&root, &outside).contains("not a worktree Nova") && kept(&root, &root).contains("not a worktree Nova"));
    git(&root, &["worktree", "lock", "--reason", "mine", &picked.to_string_lossy()]);
    assert_eq!(kept(&root, picked), "git says it is locked");
    git(&root, &["worktree", "unlock", &picked.to_string_lossy()]);
    assert!(stale("claude session x (pid 4294967294)") || !cfg!(windows));
    assert!(!stale(&format!("claude session x (pid {})", std::process::id())) && !stale("by hand"));

    put(merged, "target/out.bin", "x");
    let threads = made.iter().map(|p| (p.clone(), name(p), p != picked)).collect();
    let crew = Crew { roots: vec![root.clone()], threads, held: vec![(squashed.join("src"), "Busy".into())] };
    let dry = sweep(&crew, None);
    assert!(dry.starts_with("Dry run") && dry.contains("with its ignored target") && dry.contains("\"Busy\" still works there") && !dry.contains(&name(picked)), "an unfinished thread is not even listed: {dry}");
    let key = verify(&ask(&root, merged)).key();
    assert!(sweep(&crew, Some(&[key.clone(), "x@1".into()])).starts_with("Nothing was removed") && merged.exists());
    assert_eq!(sweep(&crew, Some(&[key.clone()])), format!("- {key}: removed"));
    assert!(!merged.exists() && run(&root, &["rev-parse", "-q", "--verify", &branch(merged)]).is_err());
    assert!(made[1..].iter().all(|p| p.exists()) && outside.exists());
    let item = verify(&ask(&root, squashed));
    commit(squashed, "s2.rs", "more\n");
    assert!(remove(&item).is_err() && squashed.exists(), "work added after the check stops it");
}

#[test]
fn removing_never_follows_a_link_out_of_the_worktree() {
    let (base, root) = repo();
    let (path, outside) = (thread(&root, "links"), base.0.join("outside"));
    put(&outside, "precious.txt", "keep");
    std::fs::create_dir_all(path.join("target")).unwrap();
    let link = path.join("target").join("away");
    #[cfg(windows)]
    git::output(&root, "cmd", &["/C", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert!(std::fs::symlink_metadata(&link).is_ok());
    remove(&verify(&ask(&root, &path))).unwrap();
    assert!(!path.exists() && outside.join("precious.txt").exists());
    assert_eq!(std::fs::read_dir(trees(&root)).unwrap().flatten().filter(|e| e.path().is_dir()).count(), 0);
}

#[test]
fn an_overlap_is_found_in_the_function_both_changed() {
    let (base, root) = repo();
    let (one, two) = (thread(&root, "One"), thread(&root, "Two"));
    commit(&one, "a.rs", "fn one() {\n    10;\n}\n\nfn two() {\n    2;\n}\n");
    put(&two, "a.rs", "fn one() {\n    1;\n}\n\nfn two() {\n    20;\n}\n");
    let dir = base.0.join("state");
    assert!(overlap::between(&dir, &one, &two).is_empty(), "two functions of one file");
    put(&two, "a.rs", "fn one() {\n    11;\n}\n\nfn two() {\n    20;\n}\n");
    assert_eq!(overlap::between(&dir, &one, &two), [("a.rs".to_string(), "fn one() {".to_string())], "one committed, the other not yet");
}

#[test]
fn a_test_command_that_never_ends_is_stopped() {
    let dir = std::env::temp_dir();
    let ping = format!("{}\\System32\\ping.exe -n 60 127.0.0.1", std::env::var("SystemRoot").unwrap_or_default());
    let (ok, said) = shell(&dir, if cfg!(windows) { &ping } else { "sleep 60" }, Duration::from_millis(400));
    assert!(!ok && said.contains("Nova stopped it"), "{said}");
}

#[test]
fn a_command_a_repository_names_for_its_status_never_runs() {
    let (_base, root) = repo();
    git(&root, &["config", "core.fsmonitor", "echo x > ran.txt; true"]);
    _ = Command::new("git").args(["status"]).current_dir(&root).output().unwrap();
    assert!(root.join("ran.txt").exists(), "git itself runs it");
    std::fs::remove_file(root.join("ran.txt")).unwrap();
    assert_eq!((git(&root, &["status", "--porcelain"]), root.join("ran.txt").exists()), (String::new(), false));
}
