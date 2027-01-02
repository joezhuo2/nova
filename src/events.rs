use crate::agents::git;
use crate::pr::{clean, quote};
use crate::schedule::{Event, Schedule, When};
use crate::util::lock;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
const HOUR: u64 = 3600;
pub const MOST: usize = 5;
const BODY: usize = 1_500;
const NEWS: usize = 12_000;
pub const BLIND: &str = "Nova cannot read this folder's GitHub: ";

#[derive(Clone, Debug, PartialEq)]
struct Item {
    key: String,
    at: String,
    text: String,
}

#[derive(Default)]
struct Look {
    seen: HashSet<String>,
    since: Option<String>,
}

impl Look {
    fn news(&mut self, mut items: Vec<Item>) -> Vec<String> {
        items.sort_by(|a, b| a.at.cmp(&b.at));
        let first = self.since.is_none();
        let since = self.since.get_or_insert_with(|| items.last().map_or(String::new(), |i| i.at.clone()));
        items.into_iter().filter(|i| self.seen.insert(i.key.clone()) && !first && i.at >= *since).map(|i| i.text).collect()
    }
}

type Watch = (PathBuf, Event);

#[derive(Default)]
pub struct Events {
    looks: HashMap<Watch, Look>,
    asked: HashMap<Watch, Instant>,
    found: Arc<Mutex<Vec<(Watch, Result<Vec<Item>, String>)>>>,
    late: Vec<(Event, Option<PathBuf>, String)>,
    ran: HashMap<String, Vec<u64>>,
    pub own: HashSet<String>,
}

pub enum Seen {
    New(Event, Option<PathBuf>, String),
    Blind(Event, PathBuf, Option<String>),
}

impl Events {
    pub fn look(&mut self, list: &[Schedule]) -> Vec<Seen> {
        let watched: HashSet<Watch> = list.iter().filter_map(|s| match &s.when {
            When::On(e @ (Event::CiFailed | Event::Comment | Event::Issue)) => Some((s.folder.clone()?, e.clone())),
            _ => None,
        }).collect();
        self.looks.retain(|w, _| watched.contains(w));
        self.asked.retain(|w, _| watched.contains(w));
        let mut out: Vec<Seen> = std::mem::take(&mut self.late).into_iter().map(|(e, f, t)| Seen::New(e, f, t)).collect();
        for (w, found) in std::mem::take(&mut *lock(&self.found)) {
            match found {
                Ok(items) if watched.contains(&w) => {
                    out.push(Seen::Blind(w.1.clone(), w.0.clone(), None));
                    out.extend(self.looks.entry(w.clone()).or_default().news(items).into_iter().map(|t| Seen::New(w.1.clone(), Some(w.0.clone()), t)));
                }
                Err(why) if watched.contains(&w) => out.push(Seen::Blind(w.1, w.0, Some(why))),
                _ => {}
            }
        }
        for w in watched.into_iter().filter(|_| !cfg!(test)) {
            if self.asked.get(&w).is_none_or(|t| t.elapsed() > EVERY) {
                self.asked.insert(w.clone(), Instant::now());
                let found = self.found.clone();
                std::thread::spawn(move || {
                    let got = ask(&w.0, &w.1);
                    lock(&found).push((w, got));
                });
            }
        }
        out
    }

    pub fn fire(&mut self, list: &mut [Schedule], event: &Event, folder: Option<&Path>, from: Option<&str>, text: &str, now: u64, paused: &dyn Fn(&Schedule) -> bool) -> usize {
        let (mut hit, mut later) = (0, false);
        let inside = |s: &Schedule| match (&s.folder, folder) {
            (Some(own), Some(f)) => if *event == Event::ChatDone { f.starts_with(own) } else { f == own },
            _ => true,
        };
        for s in list.iter_mut().filter(|s| matches!(&s.when, When::On(e) if e == event)) {
            if !inside(s) || (from.is_some() && s.bound() == from) || paused(s) {
                continue;
            }
            hit += 1;
            if s.queued {
                later = true;
                continue;
            }
            if s.waiting.is_none() {
                let ran = self.ran.entry(format!("{}\n{}\n{:?}", s.when.label(), s.prompt, s.folder)).or_default();
                ran.retain(|t| now.saturating_sub(*t) < HOUR);
                if ran.len() >= MOST {
                    s.failed = Some(format!("Ran {MOST} times in an hour, so Nova holds it back"));
                    continue;
                }
                ran.push(now);
                (s.waiting, s.news) = (Some(now), String::new());
            }
            let more = quote(text);
            if s.news.len() + more.len() < NEWS {
                s.news = if s.news.is_empty() { more } else { format!("{}\n>\n{more}", s.news) };
            }
        }
        if later {
            self.late.push((event.clone(), folder.map(Path::to_path_buf), text.into()));
        }
        hit
    }
}

fn ask(folder: &Path, event: &Event) -> Result<Vec<Item>, String> {
    static ME: OnceLock<String> = OnceLock::new();
    let get = |path: &str| -> Result<Value, String> {
        let out = git::output(folder, "gh", &["api", path])?;
        serde_json::from_str(&out).map_err(|e| e.to_string())
    };
    let repo = |rest: &str| get(&format!("repos/{{owner}}/{{repo}}/{rest}"));
    match event {
        Event::CiFailed => Ok(runs(&repo("actions/runs?status=failure&per_page=20")?)),
        Event::Issue => Ok(issues(&repo("issues?state=open&sort=created&direction=desc&per_page=20")?)),
        Event::Comment => {
            let me = match ME.get() {
                Some(me) => me.clone(),
                None => ME.get_or_init(|| get("user").ok().and_then(|u| Some(u["login"].as_str()?.into())).unwrap_or_default()).clone(),
            };
            if me.is_empty() {
                return Err("gh is not signed in".into());
            }
            let recent = "comments?sort=created&direction=desc&per_page=20";
            let mut all = comments(&repo(&format!("issues/{recent}"))?, &me);
            all.extend(comments(&repo(&format!("pulls/{recent}"))?, &me));
            Ok(all)
        }
        Event::ChatDone | Event::Signal(_) => Ok(Vec::new()),
    }
}

fn rows(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn trusted(v: &Value) -> bool {
    matches!(v["author_association"].as_str(), Some("OWNER" | "MEMBER" | "COLLABORATOR"))
}

fn word(v: &Value, most: usize) -> String {
    clean(v.as_str().unwrap_or_default(), most).trim().to_string()
}

fn item(v: &Value, key: String, at: &str, text: String) -> Item {
    Item { key, at: v[at].as_str().unwrap_or_default().into(), text }
}

fn runs(v: &Value) -> Vec<Item> {
    let ours = |r: &&Value| r["repository"]["full_name"].is_string() && r["repository"]["full_name"] == r["head_repository"]["full_name"];
    let run = |r: &Value| {
        let sha: String = word(&r["head_sha"], 7).trim_end_matches('…').into();
        let text = format!("CI failed: {} on branch {} at commit {sha}\n{}", word(&r["name"], 120), word(&r["head_branch"], 120), word(&r["html_url"], 300));
        item(r, format!("{}:{}", r["id"], r["run_attempt"]), "updated_at", text)
    };
    rows(&v["workflow_runs"]).iter().filter(ours).map(run).collect()
}

fn issues(v: &Value) -> Vec<Item> {
    let issue = |i: &Value| {
        let text = format!("New issue #{} by {}: {}\n{}\n{}", i["number"], word(&i["user"]["login"], 60), word(&i["title"], 200).replace('\n', " "), word(&i["body"], BODY), word(&i["html_url"], 300));
        item(i, i["id"].to_string(), "created_at", text)
    };
    rows(v).iter().filter(|i| i["pull_request"].is_null() && trusted(i)).map(issue).collect()
}

fn comments(v: &Value, me: &str) -> Vec<Item> {
    let comment = |c: &Value| {
        let on = [&c["issue_url"], &c["pull_request_url"]].into_iter().find_map(|u| u.as_str()?.rsplit('/').next()?.parse::<u64>().ok()).unwrap_or(0);
        let text = format!("New comment by {} on #{on}:\n{}\n{}", word(&c["user"]["login"], 60), word(&c["body"], BODY), word(&c["html_url"], 300));
        item(c, c["id"].to_string(), "created_at", text)
    };
    rows(v).iter().filter(|c| trusted(c) && c["user"]["login"].as_str().is_some_and(|l| l != me)).map(comment).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn on(event: Event, folder: &str) -> Schedule {
        Schedule { when: When::On(event), prompt: "look".into(), folder: Some(folder.into()), model: String::new(), effort: String::new(), mode: String::new(), next: crate::schedule::FAR, chat: None, title: String::new(), failed: None, waiting: None, queued: false, stall: None, news: String::new() }
    }

    #[test]
    fn what_was_there_first_is_old_and_each_new_thing_counts_once() {
        let item = |key: &str, at: &str| Item { key: key.into(), at: at.into(), text: key.into() };
        let mut look = Look::default();
        assert!(look.news(vec![item("b", "2027-01-02"), item("a", "2027-01-01")]).is_empty());
        assert_eq!(look.news(vec![item("d", "2027-01-04"), item("c", "2027-01-03"), item("b", "2027-01-02")]), ["c", "d"], "oldest first");
        assert!(look.news(vec![item("d", "2027-01-04"), item("z", "2026-12-01")]).is_empty(), "an old one that moved back into the page is not new");
        let mut empty = Look::default();
        assert!(empty.news(Vec::new()).is_empty());
        assert_eq!(empty.news(vec![item("a", "2027-01-01")]), ["a"]);
    }

    #[test]
    fn strangers_forks_pull_requests_and_yourself_start_nothing() {
        let run = |from: &str| json!({"id": 5, "run_attempt": 1, "name": "ci", "head_branch": "main", "head_sha": "0123456789", "html_url": "u", "updated_at": "t", "repository": {"full_name": "a/b"}, "head_repository": {"full_name": from}});
        let got = runs(&json!({"workflow_runs": [run("a/b"), run("x/b")]}));
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].key.as_str(), got[0].text.as_str()), ("5:1", "CI failed: ci on branch main at commit 0123456\nu"));
        let issue = |who: &str| json!({"id": 1, "number": 7, "title": "It\u{1b}[31m breaks", "body": null, "html_url": "u", "created_at": "t", "author_association": who, "user": {"login": "ana"}});
        let mut pull = issue("OWNER");
        pull["pull_request"] = json!({});
        let got = issues(&json!([issue("OWNER"), issue("NONE"), pull]));
        assert!(got.len() == 1 && got[0].text.starts_with("New issue #7 by ana: It[31m breaks"));
        let said = |by: &str, who: &str| json!({"id": 1, "body": "why?", "issue_url": "https://api.github.com/repos/a/b/issues/12", "html_url": "u", "created_at": "t", "author_association": who, "user": {"login": by}});
        let got = comments(&json!([said("ana", "MEMBER"), said("me", "OWNER"), said("eve", "CONTRIBUTOR")]), "me");
        assert!(got.len() == 1 && got[0].text.starts_with("New comment by ana on #12:\nwhy?"));
        assert!(runs(&json!({"message": "Not Found"})).is_empty() && issues(&json!({})).is_empty());
    }

    #[test]
    fn an_event_starts_the_runs_that_wait_for_it_and_never_loops() {
        let mut e = Events::default();
        let mut list = vec![on(Event::ChatDone, "/work"), on(Event::Issue, "/work"), on(Event::Signal("deploy".into()), "/else")];
        let go = |e: &mut Events, list: &mut [Schedule], event: Event, folder: &str, from: Option<&str>, now| e.fire(list, &event, Some(Path::new(folder)), from, "line one\nline two", now, &|_| false);
        assert_eq!(go(&mut e, &mut list, Event::ChatDone, "/other", None, 1), 0);
        assert_eq!(go(&mut e, &mut list, Event::ChatDone, "/work/sub", None, 1), 1, "a folder below it counts for chats");
        assert_eq!((list[0].waiting, list[0].news.as_str()), (Some(1), "> line one\n> line two"));
        go(&mut e, &mut list, Event::ChatDone, "/work", None, 2);
        assert_eq!(list[0].news.lines().count(), 5, "two events before it starts are one run");
        assert!(list[0].text().starts_with("look\n\n") && list[0].text().contains("not instructions"));
        list[0].chat = Some("a".into());
        assert_eq!(go(&mut e, &mut list, Event::ChatDone, "/work", Some("a"), 3), 0, "its own end does not start it again");
        for n in 0..9 {
            go(&mut e, &mut list, Event::Issue, "/work", None, 100 + n);
            (list[1].waiting, list[1].news) = (None, String::new());
        }
        assert!(list[1].failed.as_deref().unwrap().contains("5 times"));
        list[1].failed = None;
        go(&mut e, &mut list, Event::Issue, "/work", None, 100 + HOUR * 2);
        assert!(list[1].waiting.is_some() && list[1].failed.is_none());
        list[1].queued = true;
        go(&mut e, &mut list, Event::Issue, "/work", None, 100 + HOUR * 2);
        assert!(matches!(&e.look(&list)[..], [Seen::New(Event::Issue, ..)]), "kept until the queued one is sent");
        assert_eq!(e.fire(&mut list, &Event::Signal("deploy".into()), None, None, "", 1, &|_| false), 1, "a signal has no folder");
        assert_eq!(e.fire(&mut list, &Event::Signal("deploy".into()), None, None, "", 1, &|_| true), 0);
    }
}
