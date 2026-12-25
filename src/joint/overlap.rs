use super::tree::run;
use crate::agents::git;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

const NEAR: u32 = 5;
const KINDS: &str = "*.rs diff=rust\n*.py diff=python\n*.go diff=golang\n*.java diff=java\n*.kt diff=kotlin\n*.cs diff=csharp\n*.c diff=cpp\n*.h diff=cpp\n*.cc diff=cpp\n*.cpp diff=cpp\n*.hpp diff=cpp\n*.php diff=php\n*.rb diff=ruby\n*.sh diff=bash\n*.css diff=css\n*.md diff=markdown\n";
const WIDE: [&str; 9] = ["impl", "class", "mod", "namespace", "interface", "trait", "module", "object", "package"];

#[derive(Debug, Default)]
struct Touched {
    ranges: Vec<(u32, u32)>,
    text: DefaultHasher,
}

type Spots = BTreeMap<(String, String), Touched>;

fn spots(dir: &Path, tree: &Path, base: &str) -> Spots {
    let kinds = dir.join("attributes");
    if !kinds.exists() {
        _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&kinds, KINDS));
    }
    let kinds = format!("core.attributesFile={}", kinds.display());
    let args = ["-c", &kinds, "-c", "core.quotePath=false", "diff", "--no-color", "--no-ext-diff", "--no-renames", "-U0", "--src-prefix=a/", "--dst-prefix=b/", base];
    git::output(tree, "git", &args).map_or(Spots::new(), |s| parse(&s))
}

fn parse(text: &str) -> Spots {
    let mut out = Spots::new();
    let (mut file, mut left, mut at) = (String::new(), 0u32, None);
    for line in text.lines() {
        if left > 0 {
            if !line.starts_with('\\') {
                left -= 1;
                if let Some(t) = at.as_ref().and_then(|k| out.get_mut(k)) {
                    line.hash(&mut t.text);
                }
            }
            continue;
        }
        if let Some(p) = line.strip_prefix("--- ").or_else(|| line.strip_prefix("+++ ")).filter(|p| *p != "/dev/null") {
            file = p.trim_end_matches('\t').get(2..).unwrap_or_default().into();
        }
        let Some((ranges, name)) = line.strip_prefix("@@ -").and_then(|l| l.split_once(" @@")) else { continue };
        let part = |r: &str| {
            let (a, n) = r.split_once(',').unwrap_or((r, "1"));
            (a.parse::<u32>().unwrap_or(0), n.parse::<u32>().unwrap_or(0))
        };
        let Some((old, new)) = ranges.split_once(" +").map(|(o, n)| (part(o), part(n))) else { continue };
        left = old.1 + new.1;
        let key = (file.clone(), crate::agents::relay::clean(name, 80));
        let t = out.entry(key.clone()).or_default();
        t.ranges.push((old.0, old.0 + old.1.max(1) - 1));
        at = Some(key);
    }
    out
}

fn wide(name: &str) -> bool {
    name.is_empty() || name.starts_with('#') || name.split(|c: char| !c.is_alphanumeric() && c != '_').find(|w| !["pub", "export", "default", "public", "abstract", "final", "unsafe"].contains(w)).is_none_or(|w| WIDE.contains(&w))
}

fn shared(a: &Spots, b: &Spots) -> Vec<(String, String)> {
    let close = |x: &Touched, y: &Touched| x.ranges.iter().any(|r| y.ranges.iter().any(|s| r.0 <= s.1 + NEAR && s.0 <= r.1 + NEAR));
    a.iter().filter_map(|(k, x)| b.get(k).map(|y| (k, x, y))).filter(|(k, x, y)| x.text.finish() != y.text.finish() && (!wide(&k.1) || close(x, y))).map(|(k, ..)| k.clone()).collect()
}

pub fn between(dir: &Path, a: &Path, b: &Path) -> Vec<(String, String)> {
    let Ok(other) = run(b, &["rev-parse", "HEAD"]) else { return Vec::new() };
    let Ok(base) = run(a, &["merge-base", "HEAD", &other]) else { return Vec::new() };
    let mine = spots(dir, a, &base);
    if mine.is_empty() { Vec::new() } else { shared(&mine, &spots(dir, b, &base)) }
}

pub fn top(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

pub fn spelled(path: &str) -> String {
    let path = path.replace('\\', "/");
    if cfg!(windows) { path.to_lowercase() } else { path }
}

pub fn inside(folder: &Path, file: &str) -> Option<String> {
    let top = top(folder)?;
    let whole = spelled(&folder.join(file).to_string_lossy()).split('/').fold(Vec::new(), |mut all: Vec<String>, p| {
        match p {
            "." => {}
            ".." => _ = all.pop(),
            p => all.push(p.into()),
        }
        all
    }).join("/");
    whole.strip_prefix(spelled(&top.to_string_lossy()).trim_end_matches('/'))?.strip_prefix('/').filter(|r| !r.is_empty()).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_threads_overlap_only_in_the_same_function_with_different_changes() {
        let diff = |line: u32, name: &str, text: &str| parse(&format!("diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -{line},0 +{line},2 @@ {name}\n+{text}\n+--- odd\n"));
        let hit = |a: &Spots, b: &Spots| shared(a, b).into_iter().map(|s| s.1).collect::<Vec<_>>();
        assert_eq!(hit(&diff(10, "fn call(&mut self) {", "a"), &diff(90, "fn call(&mut self) {", "b")), ["fn call(&mut self) {"]);
        assert!(hit(&diff(10, "fn call()", "a"), &diff(10, "fn other()", "b")).is_empty());
        assert!(hit(&diff(10, "fn call()", "a"), &diff(10, "fn call()", "a")).is_empty(), "the same change on both sides is no conflict");
        assert!(hit(&diff(10, "impl Shell {", "a"), &diff(90, "impl Shell {", "b")).is_empty(), "a whole block is too wide a name");
        assert_eq!(hit(&diff(10, "pub class A", "a"), &diff(12, "pub class A", "b")).len(), 1, "unless the lines are close");
        assert!(wide("") && wide("export default class X") && !wide("class_name()"));
    }

    #[test]
    fn a_file_has_one_name_in_every_worktree() {
        let dir = std::env::temp_dir().join(format!("nova-inside-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        assert_eq!(inside(&dir.join("src"), "../src/./main.rs").as_deref(), Some("src/main.rs"));
        assert_eq!(inside(&dir, &dir.join("docs").join("a.md").to_string_lossy()).as_deref(), Some("docs/a.md"));
        assert_eq!(inside(&dir, "../elsewhere.rs"), None);
        _ = std::fs::remove_dir_all(&dir);
    }
}
