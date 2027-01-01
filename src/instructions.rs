use crate::util::lock;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "NOVA.md";
const STATE: &str = "instructions.json";
const ONLY: &str = "<!-- nova:only";
const END: &str = "<!-- nova:end -->";
const IMPORT: &str = "<!-- nova:import";
const IMPORTED: &str = "<!-- nova:imported -->";
const READS_IMPORTS: [&str; 3] = ["claude", "gemini", "qwen"];
const IMPORT_BYTES: u64 = 1 << 16;

pub const FILES: [(&str, &str, &str, &str); 9] = [
    ("claude", ".claude", "CLAUDE.md", "CLAUDE.md"),
    ("codex", ".codex", "AGENTS.md", "AGENTS.md"),
    ("opencode", ".config/opencode", "AGENTS.md", "AGENTS.md"),
    ("kiro", ".kiro/steering", "nova.md", ".kiro/steering/nova.md"),
    ("copilot", ".copilot", "copilot-instructions.md", ".github/copilot-instructions.md"),
    ("gemini", ".gemini", "GEMINI.md", "GEMINI.md"),
    ("qwen", ".qwen", "QWEN.md", "QWEN.md"),
    ("antigravity", ".gemini", "GEMINI.md", "GEMINI.md"),
    ("grok", ".grok", "AGENTS.md", "AGENTS.md"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Nova {
    pub dir: PathBuf,
    pub user: PathBuf,
    pub on: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub path: PathBuf,
    pub clis: Vec<&'static str>,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub nova: PathBuf,
    pub state: PathBuf,
    pub base: PathBuf,
    pub targets: Vec<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Made {
    Generated,
    Outside,
    Missing,
}

fn under(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, s| p.join(s))
}

fn level(nova: PathBuf, n: &Nova, base: &Path, place: impl Fn(&(&str, &str, &str, &str)) -> PathBuf) -> Level {
    let mut targets: Vec<Target> = Vec::new();
    for f in &FILES {
        let (path, on) = (place(f), f.0 == "claude" || n.on.iter().any(|p| p == f.0));
        match targets.iter_mut().find(|t| t.path == path) {
            Some(t) => {
                t.clis.push(f.0);
                t.on |= on;
            }
            None => targets.push(Target { path, clis: vec![f.0], on }),
        }
    }
    Level { nova, state: n.dir.join(STATE), base: base.to_path_buf(), targets }
}

static MARKS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn levels(r: &crate::memory::Roots) -> Vec<Level> {
    let Some(n) = &r.nova else { return Vec::new() };
    let mut out = vec![level(n.dir.join(FILE), n, &n.user, |f| if f.0 == "claude" { r.home.join(f.2) } else { under(&n.user, f.1).join(f.2) })];
    out.extend(r.project.as_ref().map(|p| level(p.join(FILE), n, p, |f| under(p, f.3))));
    out
}

pub fn name(cli: &str) -> &str {
    crate::agents::acp::PROVIDERS.iter().find(|p| p.id == cli).map_or("Claude Code", |p| p.name)
}

pub fn render(text: &str, clis: &[&str]) -> String {
    let (mut out, mut keep) = (String::new(), true);
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        let tag = bare.trim().strip_prefix("<!--").and_then(|r| r.strip_suffix("-->")).map(str::trim);
        if let Some(names) = tag.and_then(|t| t.strip_prefix("nova:only")) {
            keep = names.split(',').any(|n| clis.contains(&n.trim()));
        } else if tag == Some("nova:end") {
            keep = true;
        } else if let Some(head) = bare.strip_suffix(END) {
            if keep {
                out += head;
            }
            keep = true;
        } else if keep {
            out += line;
        }
    }
    out
}

pub fn merge(parts: &[(Vec<&str>, String)]) -> String {
    let mut groups: Vec<(Vec<&str>, &str)> = Vec::new();
    for (clis, text) in parts {
        match groups.iter_mut().find(|g| g.1 == text) {
            Some(g) => g.0.extend(clis),
            None => groups.push((clis.clone(), text)),
        }
    }
    if groups.len() < 2 {
        return groups.first().map_or(String::new(), |g| g.1.to_string());
    }
    let lines: Vec<Vec<&str>> = groups.iter().map(|g| g.1.split_inclusive('\n').collect()).collect();
    let short = lines.iter().map(Vec::len).min().unwrap_or(0);
    let head = (0..short).take_while(|&i| lines.iter().all(|l| l[i] == lines[0][i])).count();
    let back = |l: &Vec<&str>, i: usize| l[l.len() - 1 - i].to_string();
    let tail = (0..short - head).take_while(|&i| lines.iter().all(|l| back(l, i) == back(&lines[0], i))).count();
    let eol = if parts.iter().any(|p| p.1.contains("\r\n")) { "\r\n" } else { "\n" };
    let mut out = lines[0][..head].concat();
    for (g, l) in groups.iter().zip(&lines) {
        let middle = l[head..l.len() - tail].concat();
        if !middle.is_empty() {
            out += &format!("{ONLY} {} -->{eol}{middle}{END}{eol}", g.0.join(","));
        }
    }
    out + &lines[0][lines[0].len() - tail..].concat()
}

fn hash(bytes: &[u8]) -> String {
    format!("{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)))
}

fn key(path: &Path) -> String {
    path.display().to_string()
}

fn load(state: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(state).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store(state: &Path, marks: &BTreeMap<String, String>) -> Result<(), String> {
    crate::config::write_whole(state, &serde_json::to_string_pretty(marks).unwrap_or_default()).map_err(|e| e.to_string())
}

fn put(path: &Path, text: &str) -> Result<(), String> {
    crate::config::write_whole(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

fn text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text", path.display()))
}

fn leaves(l: &Level, path: &Path) -> bool {
    let real = |p: &Path| p.ancestors().find_map(|d| d.canonicalize().ok());
    l.nova.parent() == Some(&l.base) && real(&l.base).zip(real(path)).is_none_or(|(base, p)| !p.starts_with(base))
}

fn own<'a>(l: &Level, path: &'a Path) -> Result<&'a Path, String> {
    if leaves(l, path) { Err(format!("{} leads out of the project, so Nova leaves it alone", path.display())) } else { Ok(path) }
}

fn written(nova: &str, t: &Target, l: &Level) -> String {
    let text = render(nova, &t.clis);
    if t.clis.iter().all(|c| READS_IMPORTS.contains(c)) {
        return text;
    }
    let from = l.targets.iter().find(|x| x.clis.contains(&"claude")).map_or(&l.nova, |x| &x.path);
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let (mut out, mut fenced) = (String::new(), false);
    for line in text.split_inclusive('\n') {
        let bare = line.trim();
        fenced ^= bare.starts_with("```");
        let file = Some(bare).filter(|b| !fenced && b.starts_with('@') && !b.contains(char::is_whitespace)).and_then(|b| crate::memory::imports(b, from).pop());
        let body = file.filter(|f| !leaves(l, f)).filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() <= IMPORT_BYTES)).and_then(|f| std::fs::read_to_string(f).ok());
        match body {
            Some(body) => out += &format!("{IMPORT} {bare} -->{eol}{}{eol}{IMPORTED}{}", body.trim_end(), &line[line.trim_end_matches(['\r', '\n']).len()..]),
            None => out += line,
        }
    }
    out
}

fn collapse(text: &str) -> String {
    let (mut out, mut held): (String, Option<(&str, String)>) = (String::new(), None);
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        match held.take() {
            Some((word, _)) if bare == IMPORTED => out += &format!("{word}{}", &line[bare.len()..]),
            Some((word, kept)) => held = Some((word, kept + line)),
            None => match bare.strip_prefix(IMPORT).and_then(|r| r.strip_suffix("-->")) {
                Some(word) => held = Some((word.trim(), line.to_string())),
                None => out += line,
            },
        }
    }
    out + &held.map_or(String::new(), |h| h.1)
}

pub fn status(l: &Level) -> Vec<(&Target, Made)> {
    let (nova, marks) = (own(l, &l.nova).and_then(text).unwrap_or_default(), load(&l.state));
    let state = |t: &Target| match std::fs::read(&t.path) {
        Err(_) => Made::Missing,
        Ok(disk) if disk == written(&nova, t, l).as_bytes() || marks.get(&key(&t.path)) == Some(&hash(&disk)) => Made::Generated,
        Ok(_) => Made::Outside,
    };
    l.targets.iter().filter(|t| t.on).map(|t| (t, state(t))).collect()
}

pub fn regenerate(l: &Level) -> Result<(usize, usize), String> {
    let _one = lock(&MARKS);
    let nova = text(own(l, &l.nova)?)?;
    let mut marks = load(&l.state);
    let (mut wrote, mut kept) = (0, 0);
    for t in l.targets.iter().filter(|t| t.on) {
        let (want, k) = (written(&nova, t, l), key(&t.path));
        match std::fs::read(&t.path) {
            Ok(disk) if disk == want.as_bytes() => _ = marks.insert(k, hash(&disk)),
            Ok(disk) if marks.get(&k) != Some(&hash(&disk)) => kept += 1,
            Err(_) if want.is_empty() || marks.get(&k).is_some_and(|m| m.is_empty()) => {}
            _ => {
                put(own(l, &t.path)?, &want)?;
                marks.insert(k, hash(want.as_bytes()));
                wrote += 1;
            }
        }
    }
    store(&l.state, &marks)?;
    Ok((wrote, kept))
}

pub fn adopt(l: &Level) -> Result<usize, String> {
    let _one = lock(&MARKS);
    if l.nova.exists() {
        return Err(format!("{FILE} is already there"));
    }
    let (mut marks, mut parts) = (load(&l.state), Vec::new());
    for t in l.targets.iter().filter(|t| t.on) {
        if t.path.is_file() {
            let found = text(own(l, &t.path)?)?;
            marks.insert(key(&t.path), hash(found.as_bytes()));
            parts.push((t.clis.clone(), collapse(&found)));
        } else {
            marks.insert(key(&t.path), String::new());
        }
    }
    if parts.is_empty() {
        return Err("There are no instruction files here to adopt".into());
    }
    crate::memory::create(&l.nova, &merge(&parts))?;
    store(&l.state, &marks)?;
    Ok(parts.len())
}

pub fn take(l: &Level, path: &Path) -> Result<(), String> {
    let (nova, found) = (text(own(l, &l.nova)?)?, collapse(&text(own(l, path)?)?));
    let parts: Vec<(Vec<&str>, String)> = l.targets.iter().map(|t| (t.clis.clone(), if t.path == path { found.clone() } else { render(&nova, &t.clis) })).collect();
    put(&l.nova, &merge(&parts))?;
    write(l, path)
}

pub fn write(l: &Level, path: &Path) -> Result<(), String> {
    let _one = lock(&MARKS);
    let t = l.targets.iter().find(|t| t.path == path).ok_or("Nova does not write that file")?;
    let want = written(&text(own(l, &l.nova)?)?, t, l);
    put(own(l, path)?, &want)?;
    let mut marks = load(&l.state);
    marks.insert(key(path), hash(want.as_bytes()));
    store(&l.state, &marks)
}

pub fn forget(l: &Level) -> Result<(), String> {
    let _one = lock(&MARKS);
    let mut marks = load(&l.state);
    l.targets.iter().for_each(|t| _ = marks.remove(&key(&t.path)));
    store(&l.state, &marks)
}

pub fn add_line(l: &Level, line: &str) -> Result<(usize, usize), String> {
    let added = std::fs::OpenOptions::new().append(true).open(own(l, &l.nova)?).and_then(|mut f| std::io::Write::write_all(&mut f, format!("\n- {line}\n").as_bytes()));
    added.map_err(|e| format!("Could not add to {FILE}: {e}"))?;
    regenerate(l)
}

pub fn said(done: Result<(usize, usize), String>, what: &str) -> (bool, String) {
    let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
    match done {
        Ok((wrote, 0)) => (true, format!("{what}; wrote {} from {FILE}", files(wrote))),
        Ok((wrote, kept)) => (true, format!("{what}; wrote {}, left {} changed outside Nova as it is", files(wrote), files(kept))),
        Err(e) => (false, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-instructions-{}-{name}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn roots(dir: &Path, on: &[&str]) -> crate::memory::Roots {
        let nova = Nova { dir: dir.join("appdata"), user: dir.join("home"), on: on.iter().map(|s| s.to_string()).collect() };
        crate::memory::Roots { home: dir.join("home").join(".claude"), project: Some(dir.join("code")), managed: dir.join("managed.md"), name: None, demo: false, nova: Some(nova) }
    }

    fn put(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_table_places_each_cli_file_and_shares_one_file_between_clis() {
        let dir = temp("table");
        let ls = levels(&roots(&dir, &["codex", "kiro", "gemini"]));
        let (user, project) = (&ls[0], &ls[1]);
        assert_eq!(user.nova, dir.join("appdata").join("NOVA.md"));
        assert_eq!(project.nova, dir.join("code").join("NOVA.md"));
        let find = |l: &Level, p: PathBuf| l.targets.iter().find(|t| t.path == p).cloned().unwrap();
        assert_eq!(find(user, dir.join("home").join(".claude").join("CLAUDE.md")).clis, ["claude"]);
        assert_eq!(find(user, dir.join("home").join(".codex").join("AGENTS.md")).clis, ["codex"]);
        assert_eq!(find(user, dir.join("home").join(".gemini").join("GEMINI.md")).clis, ["gemini", "antigravity"]);
        let agents = find(project, dir.join("code").join("AGENTS.md"));
        assert!(agents.clis == ["codex", "opencode", "grok"] && agents.on, "one AGENTS.md for every CLI that reads it");
        assert!(find(project, dir.join("code").join(".kiro").join("steering").join("nova.md")).on);
        assert!(!find(project, dir.join("code").join("QWEN.md")).on, "a provider that is off gets no file");
        assert_eq!(project.targets.len(), 6);
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_blocks_go_to_the_clis_they_name_and_their_markers_never_reach_a_file() {
        let nova = "Shared\n<!-- nova:only claude,codex -->\nFor two\n<!-- nova:end -->\nAll again\n<!--nova:only gemini-->\r\nGemini\r\n<!-- nova:end -->\r\n";
        assert_eq!(render(nova, &["claude"]), "Shared\nFor two\nAll again\n");
        assert_eq!(render(nova, &["gemini", "antigravity"]), "Shared\nAll again\nGemini\r\n");
        assert_eq!(render(nova, &["kiro"]), "Shared\nAll again\n");
        assert_eq!(render("a\n<!-- nova:only codex -->\nb<!-- nova:end -->\n", &["claude"]), "a\n");
        assert_eq!(render("a\n<!-- nova:only codex -->\nb<!-- nova:end -->\n", &["codex"]), "a\nb", "an end marker on the last line leaves no line break");
    }

    #[test]
    fn adopting_then_regenerating_gives_every_file_back_byte_for_byte_and_creates_none() {
        let dir = temp("adopt");
        let code = dir.join("code");
        let claude = "# Api\r\n\r\nBuild with cargo.\r\n\r\n@docs/architecture.md\r\nKeep it small";
        let agents = "# Api\n\nBuild with cargo.\n\nCodex: run the linter too.\n";
        put(code.join("CLAUDE.md"), claude);
        put(code.join("AGENTS.md"), agents);
        put(code.join("GEMINI.md"), claude);
        put(code.join(".kiro").join("steering").join("team.md"), "theirs");
        let r = roots(&dir, &["codex", "gemini", "qwen", "kiro", "copilot"]);
        let project = &levels(&r)[1];
        assert_eq!(adopt(project), Ok(3));
        let nova = std::fs::read_to_string(&project.nova).unwrap();
        assert!(nova.contains("@docs/architecture.md\r\n"), "imports stay as written, so the copy beside the original keeps them working");
        assert_eq!(regenerate(project), Ok((0, 0)));
        assert_eq!(std::fs::read_to_string(code.join("CLAUDE.md")).unwrap(), claude, "CRLF and no final line break kept");
        assert_eq!(std::fs::read_to_string(code.join("GEMINI.md")).unwrap(), claude);
        assert_eq!(std::fs::read_to_string(code.join("AGENTS.md")).unwrap(), agents);
        for none in [code.join("QWEN.md"), code.join(".github").join("copilot-instructions.md"), code.join(".kiro").join("steering").join("nova.md")] {
            assert!(!none.exists(), "{} had no file before, so it gets none", none.display());
        }
        assert_eq!(std::fs::read_to_string(code.join(".kiro").join("steering").join("team.md")).unwrap(), "theirs");
        assert!(status(project).iter().all(|(t, m)| *m == if t.path.exists() { Made::Generated } else { Made::Missing }));
        assert_eq!(adopt(project), Err("NOVA.md is already there".into()));
        let user = &levels(&r)[0];
        assert!(adopt(user).is_err() && !user.nova.exists(), "no files, nothing to adopt");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_import_line_is_written_out_in_full_for_a_cli_that_does_not_read_imports() {
        let dir = temp("imports");
        let code = dir.join("code");
        let read = |name: &str| std::fs::read_to_string(code.join(name)).unwrap();
        put(code.join("notes.md"), "Index line\n");
        let project = levels(&roots(&dir, &["codex", "qwen", "kiro"])).remove(1);
        let nova = "Top\n@notes.md\n```\n@notes.md\n```\n@missing.md\nSee @notes.md here\nEnd\n";
        put(project.nova.clone(), nova);
        assert_eq!(regenerate(&project), Ok((4, 0)));
        assert_eq!((read("CLAUDE.md").as_str(), read("QWEN.md").as_str()), (nova, nova), "a CLI that reads imports keeps the line");
        let full = |body: &str| format!("Top\n<!-- nova:import @notes.md -->\n{body}\n<!-- nova:imported -->\n```\n@notes.md\n```\n@missing.md\nSee @notes.md here\nEnd\n");
        assert_eq!(read("AGENTS.md"), full("Index line"), "only a whole-line import of a file that is there, outside code");
        assert_eq!(read(".kiro/steering/nova.md"), full("Index line"), "a file in another folder reads the import from where Claude reads it");
        assert_eq!(regenerate(&project), Ok((0, 0)));
        put(code.join("notes.md"), "Index line\nSecond\n");
        assert!(status(&project).iter().all(|(_, m)| *m == Made::Generated), "a changed import is not a hand edit");
        assert_eq!(regenerate(&project), Ok((2, 0)), "the changed import is written again");
        assert_eq!(read("AGENTS.md"), full("Index line\nSecond"));
        put(code.join("AGENTS.md"), &(full("Index line\nSecond") + "Mine\n"));
        take(&project, &code.join("AGENTS.md")).unwrap();
        let nova = std::fs::read_to_string(&project.nova).unwrap();
        assert!(nova.contains("Top\n@notes.md\n") && nova.contains("Mine\n") && !nova.contains("Index line"), "taking a file back keeps the import a line: {nova}");
        assert_eq!(read("AGENTS.md"), full("Index line\nSecond") + "Mine\n");
        assert_eq!(collapse("a\n<!-- nova:import @x.md -->\nb\n"), "a\n<!-- nova:import @x.md -->\nb\n", "a part with no end is left as it is");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_never_brings_in_or_writes_a_file_outside_its_folder() {
        let dir = temp("outside");
        let code = dir.join("code");
        put(dir.join("private.md"), "Private line\n");
        put(code.join("docs").join("in.md"), "Inside line\n");
        let ls = levels(&roots(&dir, &["codex"]));
        let full = dir.join("private.md").display().to_string();
        let nova = format!("@../private.md\n@{full}\n@docs/../../private.md\n@docs/in.md\n");
        put(ls[1].nova.clone(), &nova);
        regenerate(&ls[1]).unwrap();
        let agents = std::fs::read_to_string(code.join("AGENTS.md")).unwrap();
        assert!(!agents.contains("Private line") && agents.contains("@../private.md\n"), "the line stays as written: {agents}");
        assert!(agents.contains("Inside line"));
        put(ls[0].nova.clone(), &format!("@{full}\n"));
        regenerate(&ls[0]).unwrap();
        let agents = std::fs::read_to_string(dir.join("home").join(".codex").join("AGENTS.md")).unwrap();
        assert!(agents.contains("Private line"), "the user's own file imports from where the user says: {agents}");
        #[cfg(unix)]
        {
            std::fs::remove_file(code.join("AGENTS.md")).unwrap();
            std::os::unix::fs::symlink(dir.join("private.md"), code.join("AGENTS.md")).unwrap();
            assert!(write(&ls[1], &code.join("AGENTS.md")).is_err() && take(&ls[1], &code.join("AGENTS.md")).is_err());
            assert_eq!(std::fs::read_to_string(dir.join("private.md")).unwrap(), "Private line\n");
        }
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hand_edit_is_never_overwritten_until_it_is_taken_or_overwritten() {
        let dir = temp("edits");
        let code = dir.join("code");
        let project = levels(&roots(&dir, &["codex"])).remove(1);
        put(project.nova.clone(), "One\n<!-- nova:only codex -->\nCodex only\n<!-- nova:end -->\n");
        assert_eq!(regenerate(&project), Ok((2, 0)), "a new NOVA.md writes the files of Claude and the providers that are on");
        assert_eq!(std::fs::read_to_string(code.join("CLAUDE.md")).unwrap(), "One\n");
        assert_eq!(std::fs::read_to_string(code.join("AGENTS.md")).unwrap(), "One\nCodex only\n");
        put(code.join("AGENTS.md"), "Mine\n");
        put(project.nova.clone(), "Two\n<!-- nova:only codex -->\nCodex only\n<!-- nova:end -->\n");
        assert_eq!(regenerate(&project), Ok((1, 1)));
        assert_eq!(std::fs::read_to_string(code.join("AGENTS.md")).unwrap(), "Mine\n", "changed outside Nova, so left alone");
        assert_eq!(std::fs::read_to_string(code.join("CLAUDE.md")).unwrap(), "Two\n");
        assert_eq!(status(&project).iter().map(|(_, m)| *m).collect::<Vec<_>>(), [Made::Generated, Made::Outside]);
        take(&project, &code.join("AGENTS.md")).unwrap();
        let nova = std::fs::read_to_string(&project.nova).unwrap();
        for t in &project.targets {
            let disk = if t.path.exists() { std::fs::read_to_string(&t.path).unwrap() } else { "Two\n".into() };
            assert_eq!(render(&nova, &t.clis), disk, "{}", t.path.display());
        }
        assert_eq!(render(&nova, &["codex"]), "Mine\n");
        assert!(status(&project).iter().all(|(_, m)| *m == Made::Generated));
        put(code.join("CLAUDE.md"), "Edited\n");
        write(&project, &code.join("CLAUDE.md")).unwrap();
        assert_eq!(std::fs::read_to_string(code.join("CLAUDE.md")).unwrap(), "Two\n", "Overwrite writes it from NOVA.md");
        assert_eq!(add_line(&project, "Use tabs"), Ok((2, 0)));
        assert_eq!(std::fs::read_to_string(code.join("CLAUDE.md")).unwrap(), "Two\n\n- Use tabs\n");
        forget(&project).unwrap();
        std::fs::remove_file(&project.nova).unwrap();
        assert!(load(&project.state).is_empty() && code.join("CLAUDE.md").is_file(), "removing NOVA.md forgets the files and leaves them");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_nova_md_creates_no_files() {
        let dir = temp("empty");
        let project = levels(&roots(&dir, &["codex"])).remove(1);
        put(project.nova.clone(), "");
        assert_eq!(regenerate(&project), Ok((0, 0)));
        assert!(!dir.join("code").join("CLAUDE.md").exists());
        _ = std::fs::remove_dir_all(&dir);
    }
}
