use crate::pr::clean;
use crate::review::{SILENT, ask, gh};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const TITLE_CHARS: usize = 256;
pub const BODY_CHARS: usize = 65_536;
const FACTS: &str = "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){nameWithOwner hasIssuesEnabled isArchived viewerPermission labels(first:100,orderBy:{field:NAME,direction:ASC}){nodes{name description}} assignableUsers(first:100){nodes{login}} milestones(first:50,states:OPEN){nodes{number title}} issueTemplates{name title body about labels(first:20){nodes{name}}}}}";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub repo: String,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub people: Vec<String>,
    pub milestone: Option<u64>,
    pub posted: Vec<(String, String)>,
}

impl Form {
    pub fn end(&mut self, sent: &Sent) {
        if *sent != Sent::Unsure || self.posted.len() > 1 {
            self.posted.pop();
        }
    }

    pub fn landed(&mut self) {
        let Some((title, body)) = self.posted.first().cloned() else { return };
        self.posted.clear();
        let Some(rest) = self.body.strip_prefix(body.as_str()) else { return };
        self.body = rest.trim_start().into();
        if self.title == title {
            self.title.clear();
        }
        if self.title.is_empty() && self.body.is_empty() {
            *self = Form { repo: std::mem::take(&mut self.repo), ..Form::default() };
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub name: String,
    pub about: String,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub repo: String,
    pub shut: &'static str,
    pub sorts: bool,
    pub labels: Vec<(String, String)>,
    pub people: Vec<String>,
    pub milestones: Vec<(u64, String)>,
    pub templates: Vec<Template>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub repo: String,
    pub folder: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sent {
    #[default]
    No,
    Busy,
    Done(String, u64, String),
    Failed(String),
    Unsure,
}

#[derive(Default)]
pub struct Load {
    pub places: Vec<Place>,
    pub looking: bool,
    pub facts: Option<Arc<Facts>>,
    pub busy: bool,
    pub error: Option<String>,
    pub sent: Sent,
    pub news: bool,
    asked: Vec<PathBuf>,
    turn: u64,
}

pub type Hub = Arc<Mutex<Load>>;

pub fn lock(hub: &Hub) -> MutexGuard<'_, Load> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

fn word<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn nodes<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k]["nodes"].as_array().into_iter().flatten()
}

fn bare(body: &str) -> String {
    let body = body.replace("\r\n", "\n");
    let front = body.strip_prefix("---\n").and_then(|b| b.split_once("\n---\n")).filter(|(head, _)| head.lines().any(|l| l.starts_with("name:") || l.starts_with("about:")));
    front.map_or(body.as_str(), |f| f.1.trim_start_matches('\n')).to_string()
}

pub fn facts(repo: &str, v: &Value) -> Facts {
    let names = |v: &Value| nodes(v, "labels").map(|l| word(l, "name").to_string()).filter(|n| !n.is_empty()).collect::<Vec<_>>();
    Facts {
        repo: repo.into(),
        shut: match () {
            _ if v["isArchived"] == true => "This repository is archived, so it takes no new issues",
            _ if v["hasIssuesEnabled"] == false => "Issues are turned off in this repository",
            _ => "",
        },
        sorts: matches!(word(v, "viewerPermission"), "ADMIN" | "MAINTAIN" | "WRITE" | "TRIAGE"),
        labels: nodes(v, "labels").map(|l| (word(l, "name").to_string(), clean(word(l, "description"), 120))).filter(|l| !l.0.is_empty()).collect(),
        people: nodes(v, "assignableUsers").map(|p| word(p, "login").to_string()).filter(|p| !p.is_empty()).collect(),
        milestones: nodes(v, "milestones").filter_map(|m| Some((m["number"].as_u64()?, clean(word(m, "title"), 120)))).collect(),
        templates: v["issueTemplates"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| Template { name: clean(word(t, "name"), 80), about: clean(word(t, "about"), 160), title: clean(word(t, "title"), TITLE_CHARS), body: bare(word(t, "body")), labels: names(t) })
            .collect(),
    }
}

pub fn apply(f: &mut Form, t: &Template, all: &[Template]) {
    let ours = |text: &str, of: fn(&Template) -> &str| text.trim().is_empty() || all.iter().any(|x| of(x).trim() == text.trim());
    if ours(&f.title, |x| &x.title) {
        f.title = t.title.clone();
    }
    f.body = if ours(&f.body, |x| &x.body) { t.body.clone() } else { format!("{}\n\n{}", f.body.trim_end(), t.body) };
    f.labels.retain(|l| !all.iter().any(|x| x.labels.contains(l)));
    f.labels.extend(t.labels.iter().cloned());
}

pub fn fit(f: &mut Form, facts: &Facts) -> bool {
    let was = (f.labels.len(), f.people.len(), f.milestone);
    f.labels.retain(|l| facts.sorts && facts.labels.iter().any(|x| x.0 == *l));
    f.people.retain(|p| facts.sorts && facts.people.contains(p));
    f.milestone = f.milestone.filter(|m| facts.sorts && facts.milestones.iter().any(|x| x.0 == *m));
    was != (f.labels.len(), f.people.len(), f.milestone)
}

pub fn payload(f: &Form) -> Value {
    let mut v = json!({"title": f.title.trim(), "body": f.body});
    if !f.labels.is_empty() {
        v["labels"] = json!(f.labels);
    }
    if !f.people.is_empty() {
        v["assignees"] = json!(f.people);
    }
    if let Some(m) = f.milestone {
        v["milestone"] = json!(m);
    }
    v
}

pub fn unready(l: &Load, f: &Form) -> Option<&'static str> {
    let facts = l.facts.as_ref().filter(|x| x.repo == f.repo);
    match () {
        _ if l.sent == Sent::Busy => Some("It is on its way"),
        _ if f.repo.is_empty() => Some("Choose a repository first"),
        _ if facts.is_none() && l.busy => Some("The repository is still loading"),
        _ if facts.is_none() => Some("The repository could not be read"),
        _ if facts.is_some_and(|x| !x.shut.is_empty()) => facts.map(|x| x.shut),
        _ if f.title.trim().is_empty() => Some("Write a title first"),
        _ if f.title.trim().chars().count() > TITLE_CHARS => Some("The title is longer than the 256 characters GitHub takes"),
        _ if f.body.chars().count() > BODY_CHARS => Some("The description is longer than the 65,536 characters GitHub takes"),
        _ => None,
    }
}

pub fn first<'a>(places: &'a [Place], here: &Path, done: bool) -> Option<&'a Place> {
    places.iter().find(|p| p.folder == here).or_else(|| places.first().filter(|_| done))
}

pub fn look(hub: &Hub, folders: Vec<PathBuf>) {
    {
        let mut l = lock(hub);
        if l.looking || l.asked == folders {
            return;
        }
        (l.looking, l.asked) = (true, folders.clone());
        l.places.retain(|p| folders.contains(&p.folder));
    }
    let hub = hub.clone();
    std::thread::spawn(move || {
        let mut order: Vec<usize> = (0..folders.len()).collect();
        order.sort_by_key(|i| crate::remote::split(&folders[*i]).is_some());
        for i in order {
            let Some(repo) = crate::pulls::origin_of(&folders[i]) else { continue };
            let mut l = lock(&hub);
            l.places.retain(|p| p.folder != folders[i]);
            l.places.push(Place { repo, folder: folders[i].clone() });
            l.places.sort_by_key(|p| folders.iter().position(|f| *f == p.folder));
        }
        lock(&hub).looking = false;
    });
}

pub fn learn(hub: &Hub, repo: &str) {
    let turn = {
        let mut l = lock(hub);
        l.turn += 1;
        (l.busy, l.error) = (true, None);
        l.facts = l.facts.take().filter(|f| f.repo == repo);
        l.turn
    };
    if cfg!(test) {
        return;
    }
    let (hub, repo) = (hub.clone(), repo.to_string());
    std::thread::spawn(move || {
        let got = ask(FACTS, &repo, &[]).map(|v| facts(&repo, &v));
        let mut l = lock(&hub);
        if l.turn != turn {
            return;
        }
        l.busy = false;
        match got {
            Ok(f) => l.facts = Some(Arc::new(f)),
            Err(e) => l.error = Some(e),
        }
    });
}

pub fn create(hub: &Hub, f: &Form) -> bool {
    {
        let mut l = lock(hub);
        if unready(&l, f).is_some() || matches!(l.sent, Sent::Done(..)) {
            return false;
        }
        l.sent = Sent::Busy;
    }
    if cfg!(test) {
        return true;
    }
    let (hub, f) = (hub.clone(), f.clone());
    std::thread::spawn(move || {
        let sent = match gh(&["api", "-X", "POST", &format!("repos/{}/issues", f.repo), "--input", "-"], Some(payload(&f).to_string().as_bytes())) {
            Ok(text) => made(&f.repo, &text),
            Err(e) if e.starts_with(SILENT) => Sent::Unsure,
            Err(e) => Sent::Failed(e),
        };
        let mut l = lock(&hub);
        (l.sent, l.news) = (sent, true);
    });
    true
}

fn made(repo: &str, text: &str) -> Sent {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    match v["number"].as_u64() {
        Some(n) => Sent::Done(repo.into(), n, clean(word(&v, "title"), TITLE_CHARS)),
        None => Sent::Unsure,
    }
}

pub fn render(f: &Form) -> String {
    json!({"repo": f.repo, "title": f.title, "body": f.body, "labels": f.labels, "assignees": f.people, "milestone": f.milestone, "posted": f.posted}).to_string()
}

pub fn parse(text: &str) -> Form {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    Form { repo: word(&v, "repo").into(), title: word(&v, "title").into(), body: word(&v, "body").into(), labels: list("labels"), people: list("assignees"), milestone: v["milestone"].as_u64(), posted: v["posted"].as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_str()?.into()))).collect() }
}

pub fn demo(repo: &str) -> Facts {
    let plain = ["bug", "docs", "enhancement", "good first issue", "help wanted", "a label with a very long name that does not fit in one row of the form"].map(|n| (n.to_string(), String::new()));
    let closed = repo.ends_with("field-notes");
    Facts {
        repo: repo.into(),
        shut: if closed { "This repository is archived, so it takes no new issues" } else { "" },
        sorts: !repo.ends_with("lumen-web"),
        labels: if closed { Vec::new() } else { plain.into_iter().chain((1..=90).map(|n| (format!("area/{n}"), format!("Code owned by team {n}")))).collect() },
        people: ["sam", "robin", "alex"].map(String::from).to_vec(),
        milestones: vec![(3, "2.4".into()), (4, "2.5".into())],
        templates: vec![
            Template { name: "Bug report".into(), about: "Something does not work".into(), title: String::new(), body: "## What happened\n\n\n## How to see it again\n\n1. \n\n## What you expected\n".into(), labels: vec!["bug".into()] },
            Template { name: "Feature request".into(), about: "An idea for the project".into(), title: String::new(), body: "## The problem\n\n\n## What would help\n".into(), labels: vec!["enhancement".into()] },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Form {
        Form { repo: "joe/api".into(), title: " Crash \"now\" ".into(), body: "Line\n`x`".into(), ..Form::default() }
    }

    #[test]
    fn the_payload_holds_only_what_was_chosen() {
        let mut f = form();
        assert_eq!(payload(&f), json!({"title": "Crash \"now\"", "body": "Line\n`x`"}));
        (f.labels, f.people, f.milestone) = (vec!["bug".into()], vec!["sam".into()], Some(3));
        assert_eq!(payload(&f), json!({"title": "Crash \"now\"", "body": "Line\n`x`", "labels": ["bug"], "assignees": ["sam"], "milestone": 3}));
        assert_eq!(parse(&render(&f)), f, "a draft comes back after a restart");
        assert_eq!(parse("not json"), Form::default());
    }

    #[test]
    fn facts_say_who_may_sort_and_whether_the_repository_takes_issues() {
        let v = json!({"hasIssuesEnabled": true, "isArchived": false, "viewerPermission": "READ", "labels": {"nodes": [{"name": "bug", "description": null}]}, "assignableUsers": {"nodes": [{"login": "sam"}]}, "milestones": {"nodes": [{"number": 3, "title": "2.4"}]}, "issueTemplates": [{"name": "Bug", "title": null, "body": "---\nname: Bug\nabout: x\n---\n\n<!-- hint -->\r\nSteps ![a](b) `vec![1]`\n", "about": "x", "labels": {"nodes": [{"name": "bug"}]}}]});
        let f = facts("joe/api", &v);
        assert!(!f.sorts && f.shut.is_empty() && f.templates[0].body == "<!-- hint -->\nSteps ![a](b) `vec![1]`\n" && f.milestones == [(3, "2.4".to_string())]);
        assert_eq!(bare("---\nRule\n---\ntext"), "---\nRule\n---\ntext");
        let mut draft = Form { labels: vec!["bug".into()], milestone: Some(3), ..form() };
        assert!(fit(&mut draft, &f) && draft.labels.is_empty() && draft.milestone.is_none(), "GitHub would drop them without a word");
        let mut v = v;
        v["viewerPermission"] = "TRIAGE".into();
        let mut draft = Form { labels: vec!["bug".into(), "gone".into()], milestone: Some(3), ..form() };
        assert!(fit(&mut draft, &facts("joe/api", &v)) && draft.labels == ["bug"] && draft.milestone == Some(3));
        v["hasIssuesEnabled"] = false.into();
        assert!(facts("joe/api", &v).shut.contains("turned off"));
    }

    #[test]
    fn a_doubt_stays_until_an_answer_and_later_text_stays_after_it() {
        let sent = |f: &Form| (f.title.clone(), f.body.clone());
        let mut f = form();
        f.posted.push(sent(&f));
        f.end(&Sent::Unsure);
        f.body.push_str("\n\nOne more thing");
        for again in [Sent::Failed("offline".into()), Sent::Unsure] {
            f.posted.push(sent(&f));
            f.end(&again);
            assert_eq!(f.posted, [sent(&form())], "a second try that fails says nothing about the first");
        }
        assert_eq!(parse(&render(&f)), f);
        let mut other = Form { body: "Rewritten".into(), ..f.clone() };
        f.landed();
        assert_eq!((f.title.as_str(), f.body.as_str(), f.posted.len()), ("", "One more thing", 0));
        other.landed();
        assert_eq!((other.title, other.body.as_str()), (form().title, "Rewritten"));
        let mut same = Form { labels: vec!["bug".into()], posted: vec![sent(&form())], ..form() };
        same.landed();
        assert_eq!(same, Form { repo: "joe/api".into(), ..Form::default() });
        let mut first = Form { posted: vec![sent(&form())], ..form() };
        first.end(&Sent::Failed("offline".into()));
        assert_eq!(first, form());
    }

    #[test]
    fn a_template_never_replaces_typed_text() {
        let all = demo("x/orbit-api").templates;
        let mut f = Form::default();
        apply(&mut f, &all[0], &all);
        assert!(f.body == all[0].body && f.labels == ["bug"]);
        apply(&mut f, &all[1], &all);
        assert!(f.body == all[1].body && f.labels == ["enhancement"], "an untouched template is replaced");
        f.body = "My words".into();
        apply(&mut f, &all[0], &all);
        assert!(f.body.starts_with("My words\n\n## What happened"));
    }

    #[test]
    fn one_press_makes_one_issue_and_a_bad_form_makes_none() {
        let (hub, f) = (Hub::default(), form());
        assert!(!create(&hub, &f), "nothing is known about the repository yet");
        lock(&hub).facts = Some(Arc::new(Facts { repo: "joe/api".into(), ..Facts::default() }));
        assert!(!create(&hub, &Form { title: "  ".into(), ..f.clone() }) && !create(&hub, &Form { repo: "joe/web".into(), ..f.clone() }));
        assert!(create(&hub, &f) && !create(&hub, &f), "a second press while it is sent does nothing");
        lock(&hub).sent = Sent::Failed("x".into());
        assert!(create(&hub, &f), "a failed one can be tried again");
        assert_eq!(made("joe/api", r#"{"number": 7, "title": "T"}"#), Sent::Done("joe/api".into(), 7, "T".into()));
        assert_eq!(made("joe/api", "?"), Sent::Unsure);
        let places = [Place { repo: "a/a".into(), folder: "a".into() }, Place { repo: "b/b".into(), folder: "b".into() }];
        assert_eq!([first(&places, Path::new("b"), false).map(|p| p.repo.as_str()), first(&places, Path::new("c"), false).map(|p| p.repo.as_str()), first(&places, Path::new("c"), true).map(|p| p.repo.as_str())], [Some("b/b"), None, Some("a/a")]);
    }
}
