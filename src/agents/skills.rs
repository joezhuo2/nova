use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub const SCOPES: [&str; 2] = ["User", "Project"];
const MAX_FILES: usize = 50;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub dir: PathBuf,
    pub scope: String,
    pub error: Option<String>,
    pub files: Vec<PathBuf>,
    pub edited: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Install {
    pub id: String,
    pub scope: String,
    pub path: PathBuf,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Market {
    pub name: String,
    pub source: String,
    pub plugins: Vec<(String, String)>,
}

pub fn dir(scope: usize, folder: Option<&Path>, user: Option<&Path>) -> Option<PathBuf> {
    match scope {
        0 => Some(super::settings::root(user)?.join("skills")),
        _ => Some(folder?.join(".claude").join("skills")),
    }
}

fn value(head: &str, key: &str) -> String {
    let mut lines = head.lines();
    while let Some(line) = lines.next() {
        let Some(v) = line.strip_prefix(key).and_then(|r| r.strip_prefix(':')).map(str::trim) else { continue };
        if v.starts_with(['>', '|']) {
            return lines.take_while(|l| l.starts_with([' ', '\t'])).map(str::trim).collect::<Vec<_>>().join(" ");
        }
        return v.trim_matches(['"', '\'']).to_string();
    }
    String::new()
}

pub fn parse(text: &str) -> Result<(String, String), String> {
    let (head, body) = super::settings::front(text).ok_or("SKILL.md has no --- header at its top")?;
    let about = Some(value(head, "description")).filter(|d| !d.is_empty());
    let first = || body.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty()).unwrap_or_default().to_string();
    Ok((value(head, "name"), about.unwrap_or_else(first)))
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let (mut out, mut todo, mut seen) = (Vec::new(), vec![dir.to_path_buf()], 0);
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 500 || e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(t) if t.is_file() && out.len() < MAX_FILES => out.push(e.path()),
                _ => {}
            }
        }
    }
    out.sort_by_key(|p| (p.parent() != Some(dir) || p.file_name().is_none_or(|n| n != "SKILL.md"), p.clone()));
    out
}

pub fn read(dir: &Path, scope: &str) -> Skill {
    let folder = dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let parsed = match fs::read_to_string(dir.join("SKILL.md")) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("It has no SKILL.md".into()),
        Err(e) => Err(format!("Could not read SKILL.md: {e}")),
    };
    let (name, description, error) = match parsed {
        Ok((name, about)) => (if name.is_empty() { folder } else { name }, about, None),
        Err(e) => (folder, String::new(), Some(e)),
    };
    let edited = fs::metadata(dir.join("SKILL.md")).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Skill { name, description, dir: dir.to_path_buf(), scope: scope.to_string(), error, files: files(dir), edited }
}

pub fn list(dir: &Path, scope: &str) -> Vec<Skill> {
    let dirs = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.'));
    let mut all: Vec<Skill> = dirs.map(|e| read(&e.path(), scope)).collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

pub fn installed(user: Option<&Path>) -> Vec<Install> {
    let file = super::settings::root(user).map(|r| r.join("plugins").join("installed_plugins.json"));
    let doc: Value = file.and_then(|f| fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let each = doc["plugins"].as_object().into_iter().flatten().filter_map(|(id, all)| {
        let first = all.as_array()?.first()?;
        Some(Install { id: id.clone(), scope: first["scope"].as_str().unwrap_or("user").to_string(), path: first["installPath"].as_str().map(PathBuf::from).unwrap_or_default(), version: first["version"].as_str().unwrap_or_default().to_string() })
    });
    each.collect()
}

pub fn updated(before: &[Install], after: &[Install]) -> String {
    let name = |i: &Install| i.id.split('@').next().unwrap_or_default().to_string();
    let moved: Vec<String> = before.iter().filter_map(|b| after.iter().find(|a| a.id == b.id && a.version != b.version).map(|a| format!("{} {} → {}", name(b), b.version, a.version))).collect();
    match before {
        [one] if moved.is_empty() => format!("{} {} is already the newest version", name(one), one.version),
        _ if moved.is_empty() => "Every plugin is already the newest version".into(),
        _ => format!("Updated {}: new chats load {}", moved.join(", "), if moved.len() == 1 { "it" } else { "them" }),
    }
}

pub fn plugin_skills(installs: &[Install]) -> Vec<Skill> {
    installs.iter().filter(|i| i.path.is_absolute()).flat_map(|i| list(&i.path.join("skills"), &i.id)).collect()
}

pub fn name_ok(name: &str) -> Result<(), String> {
    let plain = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !plain || name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return Err("A skill name takes lowercase letters, digits and single hyphens, up to 64 characters".into());
    }
    if name == "synced" || name == "anthropic-skills" {
        return Err(format!("Claude Code keeps the name {name} for itself"));
    }
    Ok(())
}

pub fn create(dir: &Path, text: &str) -> Result<PathBuf, String> {
    let form = "Write it as name: what it does and when Claude should use it";
    let (name, about) = text.split_once(':').map(|(n, a)| (n.trim(), a.trim())).ok_or(form)?;
    name_ok(name)?;
    if about.is_empty() || about.len() > 1536 {
        return Err(if about.is_empty() { form.into() } else { "A description takes up to 1536 characters".into() });
    }
    let folder = dir.join(name);
    if folder.exists() {
        return Err(format!("A skill called {name} already exists"));
    }
    fs::create_dir_all(&folder).map_err(|e| format!("Could not create the skill: {e}"))?;
    let quoted = about.split_whitespace().collect::<Vec<_>>().join(" ").replace('\\', "\\\\").replace('"', "\\\"");
    let title = name.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ");
    let body = format!("---\nname: {name}\ndescription: \"{quoted}\"\n---\n\n# {title}\n\nWrite the steps Claude should follow when it uses this skill.\n");
    let file = folder.join("SKILL.md");
    fs::write(&file, body).map(|()| file).map_err(|e| format!("Could not create the skill: {e}"))
}

pub fn delete(skill: &Path, skills: &Path, remove: impl Fn(&Path) -> bool) -> Result<(), String> {
    if skill.parent() != Some(skills) || !skill.is_dir() {
        return Err("Nova deletes only a skill folder it lists".into());
    }
    if remove(skill) { Ok(()) } else { Err(format!("Could not move {} to the Recycle Bin", skill.display())) }
}

fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@:".contains(c))
}

pub fn plugin_args(verb: &str, id: &str, scope: &str) -> Result<Vec<String>, String> {
    if !["install", "update", "uninstall"].contains(&verb) || !id_ok(id) || !super::settings::SCOPES.contains(&scope) {
        return Err(format!("{id} is not a plugin Nova can {verb}"));
    }
    Ok(["plugin", verb, id, "--scope", scope].map(String::from).into())
}

pub fn market_args(verb: &str, name: &str) -> Result<Vec<String>, String> {
    if !["update", "remove"].contains(&verb) || !id_ok(name) || name.contains(['@', ':']) {
        return Err(format!("{name} is not a marketplace name"));
    }
    Ok(["plugin", "marketplace", verb, name].map(String::from).into())
}

pub fn market_add(source: &str) -> Result<Vec<String>, String> {
    let s = source.trim();
    let repo = s.split_once('/').is_some_and(|(o, r)| !o.is_empty() && !r.is_empty() && !r.contains('/') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)));
    let url = ["https://", "http://", "git@", "ssh://"].iter().any(|p| s.starts_with(p)) && !s.contains(char::is_whitespace);
    let bytes = s.as_bytes();
    let path = s.starts_with("./") || s.starts_with("../") || s.starts_with(".\\") || s.starts_with("\\\\") || (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/'));
    if s.is_empty() || s.len() > 500 || s.starts_with('-') || s.chars().any(|c| c.is_control() || "\"<>|`".contains(c)) || !(repo || url || path) {
        return Err("Give a GitHub owner/repo, a git or https URL, or a full folder path".into());
    }
    Ok(["plugin", "marketplace", "add", s].map(String::from).into())
}

fn catalog(at: &Path) -> Vec<(String, String)> {
    let file = if at.is_file() { at.to_path_buf() } else { at.join(".claude-plugin").join("marketplace.json") };
    let doc: Value = fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>();
    doc["plugins"].as_array().into_iter().flatten().filter_map(|p| Some((clean(p["name"].as_str()?), clean(p["description"].as_str().unwrap_or_default())))).collect()
}

pub fn markets(run: impl Fn(&[String]) -> Result<String, String>) -> Result<Vec<Market>, String> {
    let out = run(&["plugin", "marketplace", "list", "--json"].map(String::from))?;
    let v: Value = serde_json::from_str(&out).map_err(|e| format!("Could not read the marketplace list: {e}"))?;
    let all = v.as_array().ok_or("The marketplace list is not a list")?.iter().filter_map(|m| {
        let name = m["name"].as_str().filter(|n| id_ok(n))?.to_string();
        let source = ["repo", "url", "path"].iter().find_map(|k| m[*k].as_str()).or(m["source"].as_str()).unwrap_or_default().to_string();
        let plugins = m["installLocation"].as_str().map(|d| catalog(Path::new(d))).unwrap_or_default();
        Some(Market { name, source, plugins })
    });
    Ok(all.collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Public {
    pub source: String,
    pub name: String,
    pub installs: u64,
}

const TOP: &str = "https://skills.sh/api/skills/all-time/0";

pub fn public_url(query: &str) -> String {
    if query.chars().count() < 2 {
        return TOP.into();
    }
    let q: String = query.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("https://skills.sh/api/search?limit=30&q={q}")
}

fn word_ok(w: &str) -> bool {
    !w.is_empty() && w.len() <= 100 && !w.starts_with(['-', '.']) && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub fn public(text: &str) -> Result<Vec<Public>, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| "skills.sh did not answer with a list".to_string())?;
    if let Some(e) = v["error"].as_str() {
        return Err(e.chars().filter(|c| !c.is_control()).take(200).collect());
    }
    let one = |s: &Value| {
        let (source, name) = (s["source"].as_str()?, s["skillId"].as_str()?);
        let ok = source.split_once('/').is_some_and(|(owner, repo)| word_ok(owner) && word_ok(repo)) && word_ok(name);
        ok.then(|| Public { source: source.into(), name: name.into(), installs: s["installs"].as_u64().unwrap_or(0) })
    };
    Ok(v["skills"].as_array().ok_or("skills.sh did not answer with a list")?.iter().filter_map(one).take(60).collect())
}

pub fn public_args(p: &Public) -> Vec<String> {
    ["npx", "-y", "skills", "add", &p.source, "-s", &p.name, "-g", "-a", "claude-code", "-y", "--copy"].map(String::from).into()
}

pub fn public_add(p: &Public, env: &[(String, String)], user: Option<&Path>) -> Result<String, String> {
    let words = public_args(p);
    let mut cmd = std::process::Command::new(if cfg!(windows) { "cmd" } else { "npx" });
    cmd.args(if cfg!(windows) { ["/C".to_string()].iter().chain(&words).cloned().collect::<Vec<_>>() } else { words[1..].to_vec() });
    cmd.envs(env.iter().map(|(k, v)| (k, v))).env("DISABLE_TELEMETRY", "1").env("NO_COLOR", "1").stdin(std::process::Stdio::null());
    if let Some(u) = user {
        cmd.env("CLAUDE_CONFIG_DIR", u);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    const NO_NODE: &str = "Install Node.js first: npx was not found";
    let out = cmd.output().map_err(|_| NO_NODE.to_string())?;
    let landed = dir(0, None, user).is_some_and(|d| d.join(&p.name).join("SKILL.md").is_file());
    if out.status.success() && landed {
        return Ok(format!("Installed the skill {}: new chats load it", p.name));
    }
    let said = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if said.contains("is not recognized") {
        return Err(NO_NODE.into());
    }
    let plain = |l: &str| l.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').collect::<String>().trim().to_string();
    let why = said.lines().map(plain).filter(|l| l.chars().any(char::is_alphanumeric)).last();
    Err(why.filter(|_| !out.status.success()).unwrap_or_else(|| format!("npx skills add did not put {} in your skills folder", p.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_skills_are_read_from_skills_sh_and_only_checked_words_reach_the_install_command() {
        let said = r#"{"skills":[{"id":"anthropics/skills/pdf","source":"anthropics/skills","skillId":"pdf","name":"pdf","installs":254093},{"source":"evil/repo & calc","skillId":"x","installs":1},{"source":"a/b","skillId":"-g","installs":1},{"source":"a/b","skillId":"ok_1.2"}]}"#;
        let found = public(said).unwrap();
        assert_eq!(found, [Public { source: "anthropics/skills".into(), name: "pdf".into(), installs: 254093 }, Public { source: "a/b".into(), name: "ok_1.2".into(), installs: 0 }]);
        assert_eq!(public_args(&found[0]).join(" "), "npx -y skills add anthropics/skills -s pdf -g -a claude-code -y --copy");
        assert_eq!(public(r#"{"error":"Query must be at least 2 characters"}"#), Err("Query must be at least 2 characters".into()));
        assert!(public("<html>").is_err());
        assert_eq!(public_url("p"), TOP, "a query too short to search lists the most installed");
        assert_eq!(public_url("pdf & docs"), "https://skills.sh/api/search?limit=30&q=pdf%20%26%20docs");
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-skills-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn skills_are_found_with_their_frontmatter_and_a_broken_one_says_why() {
        let dir = temp("list");
        let write = |rel: &str, text: &str| {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        write("review/SKILL.md", "---\nname: code-review\ndescription: \"Reviews a diff\"\n---\nBody");
        write("review/reference.md", "more");
        write("review/scripts/check.py", "print()");
        write("folded/SKILL.md", "---\ndescription: >\n  Writes release\n  notes\n---\n");
        write("bare/SKILL.md", "# Plain title\nNo header here");
        fs::create_dir_all(dir.join("empty")).unwrap();
        let all = list(&dir, "user");
        _ = fs::remove_dir_all(&dir);
        let rows: Vec<(&str, &str, Option<&str>)> = all.iter().map(|s| (s.name.as_str(), s.description.as_str(), s.error.as_deref())).collect();
        assert_eq!(rows, [
            ("bare", "", Some("SKILL.md has no --- header at its top")),
            ("code-review", "Reviews a diff", None),
            ("empty", "", Some("It has no SKILL.md")),
            ("folded", "Writes release notes", None),
        ]);
        let names: Vec<String> = all[1].files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names[0], "SKILL.md", "SKILL.md comes first");
        assert_eq!(names.len(), 3, "files in subfolders are listed too");
        assert_eq!(parse("---\nname: x\n---\n\n## Does things\n").unwrap().1, "Does things", "with no description the first line of the body stands in");
    }

    #[test]
    fn skill_names_take_lowercase_letters_digits_and_single_hyphens() {
        for good in ["review", "pdf-2-text", "a"] {
            assert!(name_ok(good).is_ok(), "{good}");
        }
        for bad in ["", "Review", "two words", "-lead", "trail-", "a--b", "x/y", "..", "synced", "anthropic-skills", &"a".repeat(65)] {
            assert!(name_ok(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_skill_is_created_with_a_template_and_deleted_only_from_its_own_folder() {
        let home = temp("create");
        let skills = home.join(".claude").join("skills");
        assert!(create(&skills, "Bad Name: x").is_err());
        assert!(create(&skills, "notes").is_err(), "it needs a description");
        let file = create(&skills, "release-notes: Writes \"release\" notes: from the git log").unwrap();
        assert!(create(&skills, "release-notes: again").unwrap_err().contains("already exists"));
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("---\nname: release-notes\ndescription: \"Writes \\\"release\\\" notes: from the git log\"\n---\n\n# Release Notes\n"));
        let made = read(file.parent().unwrap(), "user");
        assert_eq!((made.name.as_str(), made.error), ("release-notes", None));
        assert!(delete(&home, &skills, |_| true).is_err(), "a folder outside the skills folder is refused");
        assert!(delete(&skills.join("missing"), &skills, |_| true).is_err());
        delete(file.parent().unwrap(), &skills, |p| fs::remove_dir_all(p).is_ok()).unwrap();
        let left = list(&skills, "user");
        _ = fs::remove_dir_all(&home);
        assert!(left.is_empty());
    }

    #[test]
    fn plugin_and_marketplace_commands_are_built_from_checked_words() {
        assert_eq!(plugin_args("update", "hello@market", "user").unwrap(), ["plugin", "update", "hello@market", "--scope", "user"]);
        assert_eq!(plugin_args("uninstall", "hello@market", "project").unwrap(), ["plugin", "uninstall", "hello@market", "--scope", "project"]);
        assert!(plugin_args("enable", "hello@market", "user").is_err());
        assert!(plugin_args("update", "--all", "user").is_err() && plugin_args("update", "a b", "user").is_err() && plugin_args("update", "x", "everywhere").is_err());
        assert_eq!(market_args("remove", "claude-code-plugins").unwrap(), ["plugin", "marketplace", "remove", "claude-code-plugins"]);
        assert!(market_args("update", "a&b").is_err());
        for good in ["anthropics/claude-code", "https://example.com/market.git", "git@github.com:o/r.git", "C:\\Users\\me\\My Market", "./market"] {
            assert_eq!(market_add(good).unwrap(), ["plugin", "marketplace", "add", good], "{good}");
        }
        for bad in ["", "--scope project", "owner", "a/b/c d", "https://x.com/a b", "C:\\x\" & calc", "market\n"] {
            assert!(market_add(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_update_names_each_plugin_with_its_old_and_new_version() {
        let at = |id: &str, version: &str| Install { id: id.into(), version: version.into(), ..Install::default() };
        let before = [at("stop-yap@market", "1.2.0"), at("gearshift@market", "0.4.1")];
        assert_eq!(updated(&before[..1], &[at("stop-yap@market", "1.3.0")]), "Updated stop-yap 1.2.0 → 1.3.0: new chats load it");
        assert_eq!(updated(&before[..1], &before), "stop-yap 1.2.0 is already the newest version");
        assert_eq!(updated(&before, &[at("stop-yap@market", "1.3.0"), at("gearshift@market", "0.5.0")]), "Updated stop-yap 1.2.0 → 1.3.0, gearshift 0.4.1 → 0.5.0: new chats load them");
        assert_eq!(updated(&before, &before), "Every plugin is already the newest version");
    }

    #[test]
    fn marketplaces_are_listed_with_their_source_and_plugins_from_the_cli() {
        let dir = temp("markets");
        fs::create_dir_all(dir.join(".claude-plugin")).unwrap();
        fs::write(dir.join(".claude-plugin").join("marketplace.json"), r#"{"name": "m", "plugins": [{"name": "hello", "description": "Says hello"}, {"name": "bye"}]}"#).unwrap();
        let reply = serde_json::json!([
            {"name": "local", "source": "directory", "path": "C:\\m", "installLocation": dir},
            {"name": "gh", "source": "github", "repo": "o/r", "installLocation": "C:\\nowhere"},
            {"name": "bad name;x", "source": "github"}
        ]);
        let asked = std::cell::RefCell::new(Vec::new());
        let got = markets(|args| {
            asked.borrow_mut().push(args.join(" "));
            Ok(reply.to_string())
        });
        _ = fs::remove_dir_all(&dir);
        assert_eq!(asked.into_inner(), ["plugin marketplace list --json"]);
        assert_eq!(got.unwrap(), [
            Market { name: "local".into(), source: "C:\\m".into(), plugins: vec![("hello".into(), "Says hello".into()), ("bye".into(), String::new())] },
            Market { name: "gh".into(), source: "o/r".into(), plugins: Vec::new() },
        ]);
        assert!(markets(|_| Err("claude is not installed".into())).is_err());
        assert!(markets(|_| Ok("not json".into())).is_err());
    }
}
