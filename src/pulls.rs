use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const KEPT: usize = 500;
const LOOKED_UP: usize = 200;
const BATCH: usize = 50;
const EVERY: Duration = Duration::from_secs(60);
const MOST: u64 = 99_999_999;
const TITLE_CHARS: usize = 200;
pub const GONE: &str = "Not found";
const DID: [&str; 6] = ["Linked", "Viewed", "Commented", "Closed", "Made", "Merged"];
type Did = &'static str;

fn known<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Did, D::Error> {
    let said = <String as serde::Deserialize>::deserialize(d)?;
    Ok(DID.into_iter().find(|k| *k == said).unwrap_or_default())
}

const VALUED: [&str; 41] = [
    "-b", "--body", "-F", "--body-file", "-t", "--title", "--json", "-q", "--jq", "-T", "--template", "-R", "--repo", "--milestone", "-l", "--label", "-a", "--assignee", "--comment", "--reason", "--reviewer", "--add-label", "--remove-label", "--add-assignee",
    "--remove-assignee", "--add-reviewer", "--remove-reviewer", "--add-project", "--remove-project", "-B", "--base", "-H", "--head", "-S", "--subject", "-A", "--author-email", "--match-head-commit", "-i", "--interval", "--duplicate-of",
];

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Touch {
    pub repo: String,
    pub number: u64,
    pub issue: bool,
    #[serde(deserialize_with = "known")]
    pub did: Did,
    pub call: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub repo: String,
    pub number: u64,
    pub issue: bool,
    pub did: String,
    pub at: u64,
    pub title: String,
    pub state: String,
    pub home: PathBuf,
    pub chat: String,
    pub chat_title: String,
}

pub struct Found {
    pub touch: Touch,
    pub folder: PathBuf,
    pub home: PathBuf,
    pub chat: String,
    pub chat_title: String,
}

#[derive(Default)]
pub struct List {
    pub rows: Vec<Row>,
    pub loaded: bool,
    pub busy: bool,
    pub error: Option<String>,
    asked: Option<Instant>,
    origins: HashMap<PathBuf, String>,
}

pub type Hub = Arc<Mutex<List>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, List> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn repo(text: &str) -> Option<String> {
    let (owner, name) = text.split_once('/')?;
    let fits = |s: &str, most: usize, more: &str| (1..=most).contains(&s.len()) && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.as_bytes().contains(&b));
    (fits(owner, 39, "-") && fits(name, 100, "-_.") && !matches!(name, "." | "..")).then(|| text.to_string())
}

fn number(text: &str) -> Option<u64> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten().filter(|n| (1..=MOST).contains(n))
}

pub fn origin(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = ["https://github.com/", "http://github.com/", "ssh://git@github.com/", "git@github.com:", "github.com/"].iter().find_map(|p| url.strip_prefix(p)).or_else(|| url.strip_prefix("https://")?.split_once("@github.com/").map(|u| u.1))?;
    let rest = rest.trim_end_matches('/');
    repo(rest.strip_suffix(".git").unwrap_or(rest))
}

pub fn links(text: &str) -> Vec<Touch> {
    let mut out: Vec<Touch> = Vec::new();
    for (at, host) in text.match_indices("github.com/") {
        let before = &text[..at];
        if !(before.ends_with("://") || before.ends_with("://www.")) {
            continue;
        }
        let mut parts = text[at + host.len()..].split('/');
        let (Some(owner), Some(name), Some(kind), Some(rest)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        let digits = &rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())];
        let ends = !rest[digits.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_');
        if let (Some(repo), true, Some(number), true) = (repo(&format!("{owner}/{name}")), matches!(kind, "pull" | "issues"), number(digits), ends) {
            if !out.iter().any(|t| t.repo == repo && t.number == number) {
                out.push(Touch { repo, number, issue: kind == "issues", did: DID[0], ..Touch::default() });
            }
        }
    }
    out
}

fn segments(command: &str) -> Vec<Vec<String>> {
    let (mut out, mut words, mut word, mut quote, mut begun) = (Vec::new(), Vec::new(), String::new(), None, false);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (q, '\\') if q != Some('\'') && chars.peek().is_some_and(|n| matches!(n, '"' | '\\' | '\n' | '$')) => {
                word.extend(chars.next().filter(|n| *n != '\n'));
            }
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => (quote, begun) = (Some(c), true),
            (None, c) if c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')') => {
                if begun || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                begun = false;
                if c == '\n' || !c.is_whitespace() {
                    out.push(std::mem::take(&mut words));
                }
            }
            (None, c) => word.push(c),
        }
    }
    if begun || !word.is_empty() {
        words.push(word);
    }
    out.push(words);
    out.retain(|w| !w.is_empty());
    out
}

fn commands(command: &str) -> Vec<Touch> {
    let mut out = Vec::new();
    if !command.contains("gh") {
        return out;
    }
    let mut loops: HashMap<String, Vec<u64>> = HashMap::new();
    for words in segments(command) {
        if let [f, name, list, values @ ..] = words.as_slice() && (f.as_str(), list.as_str()) == ("for", "in") {
            loops.insert(name.clone(), values.iter().filter_map(|v| number(v)).collect());
            continue;
        }
        let program = |w: &str| matches!(w.rsplit(['/', '\\']).next(), Some("gh" | "gh.exe"));
        let Some(at) = words.windows(2).position(|w| program(&w[0]) && matches!(w[1].as_str(), "pr" | "issue")) else { continue };
        let (issue, Some(verb)) = (words[at + 1] == "issue", words.get(at + 2)) else { continue };
        let did = match verb.as_str() {
            "create" | "new" => DID[4],
            "merge" => DID[5],
            "close" => DID[3],
            "comment" | "review" => DID[2],
            "view" | "edit" | "diff" | "checks" | "checkout" | "ready" | "reopen" | "update-branch" | "develop" | "lock" | "unlock" | "pin" | "unpin" => DID[1],
            _ => continue,
        };
        let (mut within, mut named, mut rest) = (String::new(), Vec::new(), words[at + 3..].iter());
        while let Some(w) = rest.next() {
            if let Some(r) = w.strip_prefix("--repo=") {
                within = origin(r).or_else(|| repo(r)).unwrap_or_default();
            } else if VALUED.contains(&w.as_str()) {
                let value = rest.next().map_or("", String::as_str);
                if matches!(w.as_str(), "-R" | "--repo") {
                    within = origin(value).or_else(|| repo(value)).unwrap_or_default();
                }
            } else if w.starts_with('-') || did == DID[4] {
                continue;
            } else if let Some(t) = links(w).into_iter().next() {
                named.push((t.repo, t.number));
            } else if let Some(n) = number(w) {
                named.push((String::new(), n));
            } else if let Some(values) = w.strip_prefix('$').and_then(|v| loops.get(v.trim_matches(['{', '}']))) {
                named.extend(values.iter().map(|n| (String::new(), *n)));
            } else if !named.is_empty() {
                break;
            }
        }
        if named.is_empty() {
            named.push((String::new(), 0));
        }
        out.extend(named.into_iter().map(|(repo, number)| Touch { repo: if repo.is_empty() { within.clone() } else { repo }, number, issue, did, ..Touch::default() }));
    }
    out
}

pub fn called(input: &Value, call: &str) -> Vec<Touch> {
    let text = |k: &str| input[k].as_str().unwrap_or_default();
    let mut out = commands(text("command"));
    let n = ["pull_number", "pullNumber", "issue_number"].iter().find_map(|k| Some((k.starts_with("issue"), input[*k].as_u64().filter(|n| (1..=MOST).contains(n))?)));
    if let (Some(repo), Some((issue, number))) = (repo(&format!("{}/{}", text("owner"), text("repo"))), n) {
        out.push(Touch { repo, number, issue, did: DID[1], ..Touch::default() });
    }
    for (key, did) in [("command", DID[0]), ("url", DID[1])] {
        for t in links(text(key)) {
            if !out.iter().any(|o| o.number == t.number && (o.repo.is_empty() || o.repo == t.repo)) {
                out.push(Touch { did, ..t });
            }
        }
    }
    out.iter_mut().for_each(|t| t.call = call.into());
    out
}

pub fn answered(said: &str, call: &str) -> Option<Touch> {
    let named = said.lines().find_map(|l| l.strip_prefix("url:")).and_then(|l| links(l).into_iter().next());
    named.or_else(|| links(said).pop()).map(|t| Touch { did: "", call: call.into(), ..t })
}

fn weight(did: &str) -> usize {
    DID.iter().position(|d| *d == did).unwrap_or(0)
}

pub fn note(list: &mut Vec<Touch>, mut t: Touch, most: usize) {
    if t.did.is_empty() {
        let Some(i) = list.iter().position(|o| o.number == 0 && o.call == t.call) else { return };
        let open = list.remove(i);
        t = Touch { did: open.did, at: open.at, ..t };
    }
    if let Some(i) = list.iter().position(|o| t.number > 0 && (&o.repo, o.number) == (&t.repo, t.number)) {
        let old = list.remove(i);
        t.at = t.at.max(old.at);
        t.did = if weight(old.did) > weight(t.did) { old.did } else { t.did };
    }
    if list.len() >= most {
        list.remove(0);
    }
    list.push(t);
}

fn merge(rows: &mut Vec<Row>, found: Vec<Found>, origins: &HashMap<PathBuf, String>) {
    for f in found {
        let repo = if f.touch.repo.is_empty() { origins.get(&f.folder).cloned().unwrap_or_default() } else { f.touch.repo };
        if repo.is_empty() || f.touch.number == 0 {
            continue;
        }
        let new = Row { repo, number: f.touch.number, issue: f.touch.issue, did: f.touch.did.into(), at: f.touch.at, home: f.home, chat: f.chat, chat_title: f.chat_title, ..Row::default() };
        match rows.iter_mut().find(|r| r.number == new.number && r.repo.eq_ignore_ascii_case(&new.repo)) {
            Some(r) if new.at >= r.at => {
                let did = if weight(&r.did) > weight(&new.did) { std::mem::take(&mut r.did) } else { new.did.clone() };
                *r = Row { did, issue: if r.state.is_empty() { new.issue } else { r.issue }, title: std::mem::take(&mut r.title), state: std::mem::take(&mut r.state), ..new };
            }
            Some(_) => {}
            None => rows.push(new),
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.at));
    rows.truncate(KEPT);
}

fn path() -> Option<PathBuf> {
    crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join("pulls.json"))
}

fn render(rows: &[Row]) -> Value {
    let row = |r: &Row| json!({"repo": r.repo, "number": r.number, "issue": r.issue, "did": r.did, "at": r.at, "title": r.title, "state": r.state, "home": r.home.to_string_lossy(), "chat": r.chat, "chat_title": r.chat_title});
    Value::Array(rows.iter().map(row).collect())
}

fn parse(v: &Value) -> Vec<Row> {
    let row = |r: &Value| {
        let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
        let number = r["number"].as_u64().filter(|n| (1..=MOST).contains(n))?;
        Some(Row { repo: repo(r["repo"].as_str()?)?, number, issue: r["issue"] == true, did: text("did"), at: r["at"].as_u64().unwrap_or(0), title: text("title"), state: text("state"), home: text("home").into(), chat: text("chat"), chat_title: text("chat_title") })
    };
    v.as_array().into_iter().flatten().filter_map(row).take(KEPT).collect()
}

fn change(hub: &Hub, f: impl FnOnce(&mut List)) {
    let mut l = lock(hub);
    if !l.loaded {
        l.rows = path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).map_or(Vec::new(), |v| parse(&v));
        l.loaded = true;
    }
    let before = l.rows.clone();
    f(&mut l);
    if let Some(path) = path().filter(|_| l.rows != before) {
        let part = path.with_extension("part");
        _ = path.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(&part, render(&l.rows).to_string()).and_then(|()| std::fs::rename(&part, &path));
    }
}

pub fn sync(hub: &Hub, found: Vec<Found>) {
    if cfg!(test) {
        return;
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        let known = lock(&hub).origins.clone();
        let mut asked: BTreeMap<PathBuf, String> = BTreeMap::new();
        for f in found.iter().filter(|f| f.touch.repo.is_empty() && !known.contains_key(&f.folder) && crate::remote::split(&f.folder).is_none()) {
            asked.entry(f.folder.clone()).or_insert_with(|| origin_of(&f.folder).or_else(|| origin_of(&f.home)).unwrap_or_default());
        }
        change(&hub, |l| {
            l.origins.extend(asked);
            let List { rows, origins, .. } = l;
            merge(rows, found, origins);
        });
    });
}

pub fn origin_of(folder: &Path) -> Option<String> {
    origin(&crate::agents::git::output(folder, "git", &["remote", "get-url", "origin"]).ok()?)
}

pub fn forget(hub: &Hub, chats: &[&str]) {
    let (hub, chats) = (hub.clone(), chats.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    std::thread::spawn(move || change(&hub, |l| l.rows.retain(|r| !chats.contains(&r.chat))));
}

fn query(numbers: &[u64]) -> String {
    let each: String = numbers.iter().map(|n| format!(" n{n}:issueOrPullRequest(number:{n}){{__typename ...on Issue{{title state}} ...on PullRequest{{title state isDraft}}}}")).collect();
    format!("query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{{each}}}}}")
}

fn learn(rows: &mut [Row], repo: &str, numbers: &[u64], v: &Value) {
    let found = &v["data"]["repository"];
    for r in rows.iter_mut().filter(|r| found.is_object() && r.repo == repo && numbers.contains(&r.number)) {
        let one = &found[format!("n{}", r.number)];
        let state = match one["state"].as_str() {
            Some("OPEN") if one["isDraft"] == true => "Draft",
            Some("OPEN") => "Open",
            Some("CLOSED") => "Closed",
            Some("MERGED") => "Merged",
            _ => GONE,
        };
        r.state = state.into();
        if let Some(title) = one["title"].as_str() {
            r.title = crate::pr::clean(title, TITLE_CHARS).replace('\n', " ");
            r.issue = one["__typename"] == "Issue";
        }
    }
}

pub fn refresh(hub: &Hub) {
    let mut l = lock(hub);
    if cfg!(test) || l.busy || !l.loaded || l.asked.is_some_and(|t| t.elapsed() < EVERY) {
        return;
    }
    let mut wanted: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for r in l.rows.iter().filter(|r| r.state != "Merged").take(LOOKED_UP) {
        wanted.entry(r.repo.clone()).or_default().push(r.number);
    }
    (l.asked, l.busy) = (Some(Instant::now()), !wanted.is_empty());
    drop(l);
    if wanted.is_empty() {
        return;
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        let home = std::env::home_dir().unwrap_or_default();
        let mut error = None;
        for (repo, numbers) in &wanted {
            let (owner, name) = repo.split_once('/').unwrap_or_default();
            for some in numbers.chunks(BATCH) {
                let args = ["gh", "api", "graphql", "-f", &format!("owner={owner}"), "-f", &format!("name={name}"), "-f", &format!("query={}", query(some))];
                match crate::remote::output(&home, &args, None) {
                    Ok(out) => match serde_json::from_slice::<Value>(&out.stdout).ok().filter(|v| v["data"].is_object()) {
                        Some(v) => change(&hub, |l| learn(&mut l.rows, repo, some, &v)),
                        None => error = String::from_utf8_lossy(&out.stderr).lines().find(|l| !l.trim().is_empty()).map(|l| crate::pr::clean(l.trim(), TITLE_CHARS)),
                    },
                    Err(_) => error = Some("the GitHub CLI (gh) is not installed".into()),
                }
            }
        }
        let mut l = lock(&hub);
        (l.busy, l.error) = (false, error);
    });
}

pub fn demo() -> Vec<Row> {
    let now = crate::context::now();
    let row = |repo: &str, number, issue, did: &str, mins: u64, title: &str, state: &str, chat: &str, chat_title: &str| Row { repo: format!("example/{repo}"), number, issue, did: did.into(), at: now.saturating_sub(mins * 60), title: title.into(), state: state.into(), home: repo.into(), chat: chat.into(), chat_title: chat_title.into() };
    vec![
        row("orbit-api", 42, false, "Made", 4, "Limit requests per API key", "Open", "demo-0", "Add rate limiting to the API"),
        row("orbit-api", 38, true, "Commented", 26, "Checkout test fails one run in twenty", "Open", "demo-1", "Fix the flaky checkout test"),
        row("lumen-web", 117, false, "Merged", 95, "Keep the sidebar width after a reload", "Merged", "demo-4", "Rework the sidebar"),
        row("orbit-api", 40, false, "Viewed", 180, "Move the auth middleware to its own crate", "Draft", "demo-2", "Review the auth middleware"),
        row("field-notes", 9, true, "Closed", 1500, "Search ignores accents", "Closed", "", ""),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(command: &str) -> Vec<(String, u64, bool, &'static str)> {
        called(&json!({ "command": command }), "t").into_iter().map(|t| (t.repo, t.number, t.issue, t.did)).collect()
    }

    #[test]
    fn gh_commands_name_what_they_touch() {
        let one = |repo: &str, n, issue, did| (repo.to_string(), n, issue, did);
        assert_eq!(seen("cd api && gh pr merge 12 --squash --delete-branch"), [one("", 12, false, "Merged")]);
        assert_eq!(seen("gh pr merge --squash 12"), [one("", 12, false, "Merged")]);
        assert_eq!(seen("gh issue comment -R joe/nova 5 --body \"fix 12 && gh pr merge 3\""), [one("joe/nova", 5, true, "Commented")]);
        assert_eq!(seen("gh issue close https://github.com/joe/nova/issues/7 --repo=joe/other"), [one("joe/nova", 7, true, "Closed")]);
        assert_eq!(seen("for i in 373 374; do gh issue view $i --json title; done"), [one("", 373, true, "Viewed"), one("", 374, true, "Viewed")]);
        assert_eq!(seen("gh issue edit 5 6 --milestone 3"), [one("", 5, true, "Viewed"), one("", 6, true, "Viewed")]);
        assert_eq!(seen("git push && gh pr create --title 'Fix 9' --body x"), [one("", 0, false, "Made")]);
        assert_eq!(seen("curl https://github.com/joe/nova/pull/3.diff"), [one("joe/nova", 3, false, "Linked")]);
        assert_eq!(seen("gh issue list --limit 30; gh run view 99; echo done"), []);
        assert_eq!(seen("gh pr view 12 -R '-x/$(rm)'"), [one("", 12, false, "Viewed")], "a repository that is not one is dropped");
        let mcp = called(&json!({"owner": "joe", "repo": "nova", "pull_number": 8}), "t");
        assert_eq!((mcp[0].repo.as_str(), mcp[0].number, mcp[0].issue), ("joe/nova", 8, false));
    }

    #[test]
    fn only_real_github_links_count() {
        let found = |t: &str| links(t).into_iter().map(|t| (t.repo, t.number)).collect::<Vec<_>>();
        assert_eq!(found("see https://github.com/joe/nova/pull/12#issuecomment-4, https://github.com/joe/nova/pull/12 and https://github.com/a/b.c/issues/3."), [("joe/nova".to_string(), 12), ("a/b.c".to_string(), 3)]);
        for bad in ["https://github.com/joe/nova/pull/new/fix", "https://evil.com/github.com/a/b/pull/1", "https://github.com/a b/c/pull/1", "https://github.com/-a/b/pull/1", "https://github.com/a/../pull/1", "https://github.com/a/b/pull/0", "https://github.com/a/b/pull/999999999999999999999", "https://github.com/a/b/pull/12ab"] {
            assert_eq!(found(bad), [], "{bad}");
        }
        assert_eq!(["git@github.com:joe/nova.git\n", "https://github.com/joe/nova", "https://tok@github.com/joe/nova.git", "https://gitlab.com/joe/nova"].map(origin), [Some("joe/nova".to_string()), Some("joe/nova".into()), Some("joe/nova".into()), None]);
    }

    #[test]
    fn a_made_pull_request_gets_its_number_from_the_answer() {
        let mut list = Vec::new();
        for t in called(&json!({"command": "gh pr create --fill"}), "a") {
            note(&mut list, Touch { at: 5, ..t }, 9);
        }
        assert!(list[0].number == 0);
        note(&mut list, answered("https://github.com/joe/nova/issues/1", "other").unwrap(), 9);
        assert!(list.len() == 1 && list[0].number == 0, "a link in another tool's answer is not counted");
        note(&mut list, answered("remote: https://github.com/joe/nova/pull/new/fix\nhttps://github.com/joe/nova/pull/12\n", "a").unwrap(), 9);
        note(&mut list, Touch { at: 9, did: "Viewed", number: 12, repo: "joe/nova".into(), ..Touch::default() }, 9);
        assert_eq!(list, [Touch { repo: "joe/nova".into(), number: 12, did: "Made", at: 9, ..Touch::default() }]);
        assert_eq!(answered("title:\tx\nurl:\thttps://github.com/a/b/pull/4\n--\nCloses https://github.com/a/b/issues/2", "a").unwrap().number, 4);
    }

    #[test]
    fn rows_keep_their_title_and_the_newest_chat_and_survive_a_restart() {
        let found = |repo: &str, number, did, at, chat: &str| Found { touch: Touch { repo: repo.into(), number, did, at, ..Touch::default() }, folder: "/work/api".into(), home: "/work/api".into(), chat: chat.into(), chat_title: chat.into() };
        let origins = HashMap::from([(PathBuf::from("/work/api"), "joe/api".to_string())]);
        let mut rows = Vec::new();
        merge(&mut rows, vec![found("", 3, "Made", 5, "a"), found("joe/web", 4, "Viewed", 9, "a")], &origins);
        learn(&mut rows, "joe/api", &[3], &json!({"data": {"repository": {"n3": {"__typename": "Issue", "title": "Fix\nit", "state": "OPEN"}}}}));
        learn(&mut rows, "joe/web", &[4], &json!({"data": {"repository": {"n4": null}}}));
        merge(&mut rows, vec![found("joe/api", 3, "Viewed", 20, "b"), found("", 3, "Made", 5, "a")], &origins);
        let first = &rows[0];
        assert_eq!((first.number, first.title.as_str(), first.state.as_str(), first.did.as_str(), first.chat.as_str(), first.issue), (3, "Fix it", "Open", "Made", "b", true));
        assert_eq!(rows[1].state, GONE);
        assert_eq!(parse(&render(&rows)), rows);
        assert!(parse(&json!([{"repo": "a/b;rm", "number": 1}, {"repo": "a/b", "number": 0}])).is_empty());
    }
}
