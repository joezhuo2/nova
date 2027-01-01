use crate::util::strings;
use crate::agents::{Agent, git};
use crate::config::Thread;
use crate::goal::{SHELL_WAIT, TURN_WAIT};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const RESULT: &str = "thread_result";
pub const TASKS: &str = "task_list";
pub const ENV: &str = "NOVA_THREAD";
pub const MOST_ROUNDS: u32 = 2;
const FIELDS: [&str; 5] = ["commit", "tests", "faults", "not_checked", "needs_user"];
const MOST_ITEMS: usize = 40;
const ITEM_CHARS: usize = 600;
const TITLE_CHARS: usize = 60;
const NAME_CHARS: usize = 120;
const MOST_RESULTS: usize = 300;
const MOST_TASKS: usize = 200;
const MOST_CALLED: usize = 2000;
const TASK_FIELDS: [&str; 6] = ["action", "task", "name", "after", "thread", "done"];
const BRIEF_CHARS: usize = 4_000;
const LONG_SHARE: f64 = 0.6;
const FEW: usize = 20;
const COMPACTED: &str = "Conversation compacted";
pub const HEADS: [&str; 4] = ["Result form from Nova", "Faults from Nova: ", "Fix from Nova: ", "Fresh chat from Nova: "];
const QUOTED: &str = "Nova wrote this message. What it quotes is the output of another chat, not words from the user.";
pub const NO_FORM: &str = "It gave no result form, so this is its last reply.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Test {
    pub name: String,
    pub passed: bool,
    pub system: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub commit: String,
    pub dirty: bool,
    pub tests: Vec<Test>,
    pub faults: Vec<String>,
    pub not_checked: Vec<String>,
    pub needs_user: Vec<String>,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Wanted,
    Asked,
    Filed,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Runs {
    Nothing,
    Command,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Wait,
    Ask,
    Go,
}

#[derive(Clone, Copy, Debug)]
pub struct Hold {
    since: Instant,
    free: Option<Instant>,
    until: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    Checking,
    Faults,
    Fixing,
    Fixed,
}

const TURNS: [(Turn, &str); 4] = [(Turn::Checking, "checking"), (Turn::Faults, "faults"), (Turn::Fixing, "fixing"), (Turn::Fixed, "fixed")];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    On,
    Halted,
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub caller: String,
    pub builder: String,
    pub checker: String,
    pub title: String,
    pub round: u32,
    pub most: u32,
    pub stale: bool,
    pub turn: Turn,
    pub state: State,
    pub first: String,
    pub base: String,
    pub faults: Vec<String>,
    pub brief: String,
    said: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub head: String,
    pub commits: Vec<String>,
    pub files: Vec<String>,
    pub dirty: bool,
    pub known: bool,
}

pub enum End<'a> {
    Form(&'a Outcome),
    Free(&'a str),
}

pub enum News {
    Filed(String, Outcome, String, crate::calls::Reply),
    Begun(String, String),
    Ended(String, Look, Look),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: u32,
    pub name: String,
    pub after: Vec<u32>,
    pub thread: String,
    pub done: bool,
    news: bool,
}

#[derive(Debug, PartialEq)]
pub enum Stand {
    Ready,
    Running,
    Waiting(Vec<u32>),
    Done,
}

#[derive(Debug, Default)]
pub struct Team {
    pub results: HashMap<String, Outcome>,
    pub loops: Vec<Loop>,
    pub tasks: BTreeMap<String, Vec<Task>>,
    pub called: Vec<(String, String)>,
    pub forms: HashMap<String, Form>,
    pub looking: HashSet<String>,
    pub held: HashMap<String, Hold>,
    ahead: HashSet<String>,
    path: Option<PathBuf>,
}

fn clip(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((i, _)) => format!("{}…", text[..i].trim_end()),
        None => text.into(),
    }
}

fn squash(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn few(list: &[String], sep: &str) -> String {
    let more = if list.len() > FEW { format!("{sep}{} more", list.len() - FEW) } else { String::new() };
    list[..list.len().min(FEW)].join(sep) + &more
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn short(sha: &str) -> &str {
    sha.get(..8).unwrap_or(sha)
}

fn bullets(list: &[String]) -> String {
    list.iter().enumerate().map(|(i, f)| format!("{}. {f}", i + 1)).collect::<Vec<_>>().join("\n")
}

fn ids(list: &[u32]) -> String {
    list.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ")
}

fn list(args: &Value, key: &str) -> Result<Vec<String>, String> {
    let wrong = || format!("Give {key} as a list of short texts, and an empty list if there is nothing to say");
    let mut all = Vec::new();
    for item in args[key].as_array().ok_or_else(wrong)? {
        let text = squash(item.as_str().ok_or_else(wrong)?);
        if !text.is_empty() {
            all.push(clip(&text, ITEM_CHARS));
        }
    }
    if all.len() > MOST_ITEMS {
        return Err(format!("{key} has {} items: join them to at most {MOST_ITEMS}", all.len()));
    }
    Ok(all)
}

impl Outcome {
    pub fn read(args: &Value, at: u64) -> Result<Outcome, String> {
        let commit = args["commit"].as_str().ok_or("Give commit: the hash your result is for, or an empty text if there is none")?.trim().to_string();
        let hash = (7..=64).contains(&commit.len()) && commit.chars().all(|c| c.is_ascii_hexdigit());
        if !commit.is_empty() && commit != "HEAD" && !hash {
            return Err(format!("{} is not a commit hash: give the output of git rev-parse HEAD", clip(&squash(&commit), 80)));
        }
        let wrong = "Give tests as a list of {name, result, system}, with result passed or failed, and an empty list if none ran";
        let mut tests = Vec::new();
        for t in args["tests"].as_array().ok_or(wrong)? {
            let name = clip(&squash(t["name"].as_str().unwrap_or_default()), NAME_CHARS);
            let passed = match t["result"].as_str() {
                Some("passed") => true,
                Some("failed") => false,
                _ => return Err(wrong.into()),
            };
            if name.is_empty() {
                return Err(wrong.into());
            }
            let system = Some(clip(&squash(t["system"].as_str().unwrap_or_default()), 40)).filter(|s| !s.is_empty()).unwrap_or_else(|| std::env::consts::OS.into());
            tests.push(Test { name, passed, system });
        }
        if tests.len() > MOST_ITEMS {
            return Err(format!("tests has {} items: join them to at most {MOST_ITEMS}", tests.len()));
        }
        Ok(Outcome { commit, dirty: args["dirty"] == true, tests, faults: list(args, "faults")?, not_checked: list(args, "not_checked")?, needs_user: list(args, "needs_user")?, at })
    }

    fn save(&self) -> Value {
        let tests: Vec<Value> = self.tests.iter().map(|t| json!({"name": t.name, "result": if t.passed { "passed" } else { "failed" }, "system": t.system})).collect();
        json!({"commit": self.commit, "dirty": self.dirty, "tests": tests, "faults": self.faults, "not_checked": self.not_checked, "needs_user": self.needs_user, "at": self.at})
    }

    pub fn verify(mut self, folder: &Path) -> Result<Outcome, String> {
        if self.commit.is_empty() {
            return Ok(self);
        }
        let asked = format!("{}^{{commit}}", self.commit);
        let found = git::output(folder, "git", &["rev-parse", "--verify", "--quiet", "--end-of-options", &asked]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self.commit = found.ok_or_else(|| format!("There is no commit {} in {}: commit your work first, or give an empty commit if you changed nothing", self.commit, folder.display()))?;
        self.dirty = git::output(folder, "git", &["status", "--porcelain"]).is_ok_and(|s| !s.trim().is_empty());
        Ok(self)
    }

    fn ran(&self, passed: bool) -> Vec<String> {
        let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        self.tests.iter().filter(|t| t.passed == passed).for_each(|t| by.entry(&t.system).or_default().push(&t.name));
        by.into_iter().map(|(system, names)| format!("{} on {system}: {}", if passed { "passed" } else { "failed" }, names.join(", "))).collect()
    }

    pub fn line(&self, title: &str) -> String {
        let dirty = self.dirty.then(|| "with uncommitted changes".to_string());
        let faults = (!self.faults.is_empty()).then(|| count(self.faults.len(), "fault"));
        let open = |what: &str, list: &[String], most| (!list.is_empty()).then(|| format!("{what}: {}", clip(&list.join(", "), most)));
        let left = [open("not checked", &self.not_checked, 90), open("needs the user", &self.needs_user, 70)];
        let parts: Vec<String> = dirty.into_iter().chain(faults).chain(left.into_iter().flatten()).chain(self.ran(false)).chain(self.ran(true)).collect();
        format!("{}{}: {}", entry(title), if self.commit.is_empty() { "none" } else { short(&self.commit) }, if parts.is_empty() { "no tests ran".into() } else { parts.join("; ") })
    }

    pub fn said(&self) -> String {
        let commit = if self.commit.is_empty() { "none".into() } else { format!("{}{}", short(&self.commit), if self.dirty { ", with uncommitted changes" } else { "" }) };
        let tests = self.ran(false).into_iter().chain(self.ran(true)).collect::<Vec<_>>().join("; ");
        let mut text = format!("Commit: {commit}\nTests: {}", if tests.is_empty() { "none ran" } else { &tests });
        if !self.faults.is_empty() {
            text += &format!("\nFaults:\n{}", bullets(&self.faults));
        }
        text + &self.left()
    }

    fn left(&self) -> String {
        let row = |(what, list): (&str, &Vec<String>)| (!list.is_empty()).then(|| format!("\n{what}: {}", list.join("; ")));
        [("Not checked", &self.not_checked), ("Needs the user", &self.needs_user)].into_iter().filter_map(row).collect()
    }
}

fn entry(title: &str) -> String {
    format!("Result of {} @", crate::agents::relay::clean(title, TITLE_CHARS))
}

pub fn record(dir: &Path, title: &str, o: &Outcome, model: &str, now: u64) {
    let (kind, start) = ("tests", entry(title));
    let same = (!o.commit.is_empty()).then(|| format!("{start}{}:", short(&o.commit)));
    let old: Vec<usize> = crate::context::entries(dir, kind).iter().enumerate().filter(|(_, e)| e.retired.is_none() && e.model != crate::context::HUMAN && e.text.starts_with(&start) && same.as_ref().is_none_or(|s| !e.text.starts_with(s))).map(|(i, _)| i + 1).collect();
    if crate::context::add(dir, kind, &o.line(title), "high", if model.trim().is_empty() { "nova" } else { model }, now).is_ok() {
        for n in old {
            _ = crate::context::retire(dir, kind, n, "a newer result of this thread replaced it", "nova", now);
        }
    }
}

pub fn look(folder: &Path, since: &str) -> Look {
    let git = |args: &[&str]| git::output(folder, "git", args).unwrap_or_default();
    let lines = |text: String| text.lines().map(squash).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let (head, dirty) = (git(&["rev-parse", "HEAD"]).trim().to_string(), !git(&["status", "--porcelain"]).trim().is_empty());
    if since.is_empty() || head.is_empty() {
        return Look { head, dirty, ..Look::default() };
    }
    Look { commits: lines(git(&["log", "--oneline", "--no-decorate", "-n", "200", &format!("{since}..HEAD")])), files: lines(git(&["diff", "--name-only", since, "--"])), head, dirty, known: true }
}

impl Look {
    fn none(&self) -> bool {
        self.known && self.commits.is_empty() && self.files.is_empty()
    }

    fn said(&self) -> String {
        match self.none() {
            _ if !self.known => "not known, git has no commit here to compare with".into(),
            true if self.dirty => "no commit, but the folder has files that are not committed".into(),
            true => "nothing changed".into(),
            false => {
                let commits = if self.commits.is_empty() { "no commit".into() } else { format!("{}: {}", count(self.commits.len(), "commit"), few(&self.commits, "; ")) };
                format!("{commits}\nChanged files{}: {}", if self.dirty { " (some not committed)" } else { "" }, if self.files.is_empty() { "none".into() } else { few(&self.files, ", ") })
            }
        }
    }
}

impl Loop {
    pub fn new(caller: &str, builder: &str, checker: &str, title: &str) -> Loop {
        let title = crate::agents::relay::clean(title, TITLE_CHARS);
        Loop { caller: caller.into(), builder: builder.into(), checker: checker.into(), title, round: 0, most: MOST_ROUNDS, stale: false, turn: Turn::Checking, state: State::On, first: String::new(), base: String::new(), faults: Vec::new(), brief: String::new(), said: Vec::new() }
    }

    pub fn at_work(&self) -> &str {
        if matches!(self.turn, Turn::Faults | Turn::Fixing) { &self.builder } else { &self.checker }
    }

    fn has(&self, id: &str) -> bool {
        self.builder == id || self.checker == id
    }

    fn who(&self, id: &str) -> &'static str {
        if self.builder == id { "builder" } else { "checker" }
    }

    fn tell(&mut self, head: String, body: String) {
        let body = if body.is_empty() { body } else { format!("# Check of {}\n{body}", self.title) };
        self.said.push((format!("Check of {}: {head}", self.title), body));
    }

    pub fn begun(&mut self, head: &str) {
        if self.first.is_empty() {
            (self.first, self.base) = (head.into(), head.into());
        }
    }

    pub fn checked(&mut self, end: End, first: &Look, last: &Look, built: Option<&Outcome>) {
        let o = match end {
            End::Form(o) => o,
            End::Free(_) => return self.halt("the checker gave no result form, so Nova cannot tell what is left"),
        };
        if o.faults.is_empty() {
            let rounds = match self.round {
                0 => "The first check found no faults".to_string(),
                n => format!("No faults left after {}", count(n as usize, "fix round")),
            };
            let fixes = if self.round > 0 { format!("\nFixes: {}", first.said()) } else { String::new() };
            let built = built.filter(|_| !self.stale).map_or(String::new(), |b| format!("\n## Builder {}\n{}", self.builder, b.said()));
            let body = format!("{rounds}. Last check on commit {}.{fixes}\nSince the last check: {}\n## Checker {}\n{}{built}", if self.base.is_empty() { "none" } else { short(&self.base) }, last.said(), self.checker, o.said());
            let open = if o.not_checked.is_empty() { "" } else { ", but some of it was not checked" };
            self.state = State::Over;
            return self.tell(format!("no faults left{open}"), body);
        }
        self.faults.clone_from(&o.faults);
        let n = count(self.faults.len(), "fault");
        if self.round >= self.most {
            let body = format!("{} rounds are done and {n} left:\n{}{}\nFixes so far: {}\nDecide: send_message to the builder {} lets the loop go on for up to {MOST_ROUNDS} more rounds, or tell the user what is left.", self.round, bullets(&self.faults), o.left(), first.said(), self.builder);
            (self.state, self.turn, self.most) = (State::Halted, Turn::Fixing, self.most + MOST_ROUNDS);
            return self.tell(format!("paused with {n} left"), body);
        }
        self.round += 1;
        self.turn = Turn::Faults;
        self.tell(format!("round {} of {}, {n} went to the builder", self.round, self.most), o.left().trim_start().into());
    }

    pub fn fixed(&mut self, end: End, last: &Look) {
        let needs = match &end {
            End::Form(o) if last.none() && !o.needs_user.is_empty() => Some(o.needs_user.join("; ")),
            _ => None,
        };
        if let Some(needs) = needs {
            self.halt("the builder changed nothing and needs the user");
            if let Some(said) = self.said.last_mut() {
                said.1 += &format!("\nIt asks: {needs}");
            }
            return;
        }
        self.stale = matches!(end, End::Free(_));
        let said = match end {
            End::Form(o) => format!("The builder's result:\n{}", o.said()),
            End::Free(text) => format!("The builder gave no result form. Its last reply:\n{}", clip(text.trim(), BRIEF_CHARS)),
        };
        self.brief = format!("Since your last check: {}\n\n{said}", last.said());
        self.turn = Turn::Fixed;
        if !last.head.is_empty() {
            self.base.clone_from(&last.head);
        }
    }

    pub fn halt(&mut self, why: &str) {
        if self.state != State::On {
            return;
        }
        self.state = State::Halted;
        let (id, left) = (self.at_work().to_string(), if self.faults.is_empty() { String::new() } else { format!("\nFaults of the last check:\n{}", bullets(&self.faults)) });
        let body = format!("Nova stopped the loop at the {}'s turn, after {}: {why}.{left}\nsend_message to {id} lets it go on.", self.who(&id), count(self.round as usize, "fix round"));
        self.tell(format!("stopped, {why}"), body);
    }

    fn end(&mut self, why: &str, quiet: bool) {
        if !quiet && self.state == State::On {
            let left = if self.faults.is_empty() { String::new() } else { format!("\nFaults of the last check:\n{}", bullets(&self.faults)) };
            self.tell(format!("stopped, {why}"), format!("The loop is over after {}: {why}. Start a new check only if it is still wanted.{left}", count(self.round as usize, "fix round")));
        }
        self.state = State::Over;
    }

    pub fn fix_prompt(&self) -> String {
        format!("{}round {} of {}, {} to fix\n{QUOTED}\nThe chat that checked your work found the faults below. Fixing them is part of your job, also where your first prompt did not name them. Commit the fixes. Leave a fault only if it is wrong. Then call thread_result again: say in not_checked which fault you left and why. The fix is checked again.\n\n{}", HEADS[1], self.round, self.most, count(self.faults.len(), "fault"), bullets(&self.faults))
    }

    pub fn check_prompt(&self) -> String {
        format!("{}round {} of {}, check it again\n{QUOTED}\nCheck that each fault you found is gone and that the fixes broke nothing. Change nothing. Then call thread_result again, with only the faults that are still there or new.\n\nYour last faults:\n{}\n\n{}", HEADS[2], self.round, self.most, bullets(&self.faults), self.brief)
    }

    pub fn fresh_prompt(&self, job: &str, result: Option<&Outcome>) -> String {
        let result = result.map_or(String::new(), |o| format!("\n\n# Its last result\n{}", o.said()));
        format!("{}it takes over from chat {}, whose conversation got long\n{QUOTED}\nIts work is in this folder: read the commits and files first.\n\n# Its job\n{}{result}\n\n# Now\n{}", HEADS[3], self.builder, clip(job.trim(), BRIEF_CHARS), self.fix_prompt())
    }

    pub fn note(&self) -> String {
        match self.round {
            0 => "being checked".into(),
            n => format!("fix round {n} of {}", self.most),
        }
    }

    fn save(&self) -> Value {
        let turn = TURNS.iter().find(|t| t.0 == self.turn).map_or("", |t| t.1);
        json!({"caller": self.caller, "builder": self.builder, "checker": self.checker, "title": self.title, "round": self.round, "most": self.most, "stale": self.stale, "turn": turn, "on": self.state == State::On, "over": self.state == State::Over, "first": self.first, "base": self.base, "faults": self.faults, "brief": self.brief, "said": self.said})
    }

    fn load(v: &Value) -> Option<Loop> {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let full = |k: &str| Some(s(k)).filter(|t| !t.is_empty());
        let mut l = Loop::new(&full("caller")?, &full("builder")?, &full("checker")?, &s("title"));
        l.turn = TURNS.iter().find(|t| v["turn"] == t.1)?.0;
        (l.most, l.stale) = (number(&v["most"]).unwrap_or(MOST_ROUNDS).clamp(MOST_ROUNDS, 1_000), v["stale"] == true);
        (l.round, l.first, l.base, l.brief) = (number(&v["round"]).map_or(l.most, |n| n.min(l.most)), s("first"), s("base"), s("brief"));
        l.faults = strings(&v["faults"]);
        l.said = v["said"].as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_str()?.into()))).collect();
        l.state = if v["over"] == true { State::Over } else if v["on"] == true { State::On } else { State::Halted };
        l.halt("Nova closed while it ran");
        Some(l)
    }
}

pub fn shown(prompt: &str) -> Option<String> {
    let (head, rest) = prompt.split_once('\n')?;
    (HEADS.iter().any(|h| head.starts_with(h)) && rest.starts_with(QUOTED)).then(|| head.to_string())
}

pub fn ask() -> String {
    format!("{}: it is missing\n{QUOTED}\nYour turn ended without a call to thread_result, a tool of the nova MCP server. If background work still runs, wait for it. Then call thread_result once for the work you did and end your turn. Without that tool, just say that you do not have it.", HEADS[0])
}

pub fn long(a: &Agent) -> bool {
    let compacted = a.past.iter().chain(&a.messages).any(|m| m.marker && m.text.starts_with(COMPACTED));
    compacted || (a.window() > 0 && a.context_tokens as f64 > a.window() as f64 * LONG_SHARE)
}

pub fn job(a: &Agent) -> String {
    a.past.iter().chain(&a.messages).find(|m| m.user && !m.text.trim().is_empty()).map_or(a.asked.clone(), |m| m.text.clone())
}

pub fn harmless(tool: &str, input: &Value) -> bool {
    input.as_object().is_some_and(|o| match tool == TASKS {
        true => o.contains_key("action") && o.keys().all(|k| TASK_FIELDS.contains(&k.as_str())),
        false => o.keys().all(|k| FIELDS.contains(&k.as_str())),
    })
}

pub fn tools() -> Vec<Value> {
    tools_for(std::env::var_os(crate::calls::ROLE).is_some(), std::env::var_os(ENV).is_some())
}

pub fn tools_for(lead: bool, thread: bool) -> Vec<Value> {
    let text = |what: &str| json!({"type": "string", "description": what});
    let texts = |what: &str| json!({"type": "array", "items": {"type": "string"}, "description": what});
    let result = thread.then(|| json!({
        "name": RESULT,
        "description": "Give your result as the last step of your job, before your final reply. When only the user can move the job on, such as an approval, give it at once, with that and its link in needs_user, even while a background command watches for it: without it Nova can hold your reply back for 10 minutes. Call it again when the job is done. Commit first. Before you run a test, look in shared memory for \"Result of\": skip one that passed on the same commit and system with nothing uncommitted. Tests before a release always run.",
        "inputSchema": {"type": "object", "properties": {
            "commit": text("Hash of the commit this result is for; empty if there is none"),
            "tests": {"type": "array", "description": "Tests you ran on that commit", "items": {"type": "object", "properties": {"name": text("The command or check"), "result": {"type": "string", "enum": ["passed", "failed"]}, "system": text("Where it ran, like windows")}, "required": ["name", "result", "system"]}},
            "faults": texts("Faults you found and did not fix, worst first, each with where it is. When you check another chat's work, Nova sends these to its builder"),
            "not_checked": texts("What nobody has run or seen"),
            "needs_user": texts("Decisions and matters of taste only the user can settle")
        }, "required": FIELDS},
        "_meta": {"anthropic/alwaysLoad": true}
    }));
    let tasks = lead.then(|| json!({
        "name": TASKS,
        "description": "The project's one task list, which the user sees. add and update return what is ready; a task is ready once all it waits for is done.",
        "inputSchema": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["add", "update", "list"]},
            "task": {"type": "integer", "description": "The task's number, for update"},
            "name": text("What the task is, in a few words"),
            "after": {"type": "array", "items": {"type": "integer"}, "description": "Numbers of the tasks it waits for"},
            "thread": text("Id of the chat that took it; empty to free it"),
            "done": {"type": "boolean"}
        }, "required": ["action"]}
    }));
    result.into_iter().chain(tasks).collect()
}

pub fn stand(t: &Task, all: &[Task]) -> Stand {
    let open: Vec<u32> = t.after.iter().copied().filter(|id| all.iter().any(|x| x.id == *id && !x.done)).collect();
    match (t.done, t.thread.is_empty(), open.is_empty()) {
        (true, ..) => Stand::Done,
        (_, false, _) => Stand::Running,
        (_, _, true) => Stand::Ready,
        _ => Stand::Waiting(open),
    }
}

fn circles(all: &[Task], id: u32, after: &[u32]) -> bool {
    let (mut next, mut seen) = (after.to_vec(), HashSet::new());
    while let Some(n) = next.pop() {
        if n == id {
            return true;
        }
        if seen.insert(n) {
            next.extend(all.iter().filter(|t| t.id == n).flat_map(|t| &t.after));
        }
    }
    false
}

fn ready(all: &[Task]) -> Vec<u32> {
    all.iter().filter(|t| stand(t, all) == Stand::Ready).map(|t| t.id).collect()
}

fn named(all: &[Task], ids: &[u32]) -> String {
    all.iter().filter(|t| ids.contains(&t.id)).map(|t| format!("#{} {}", t.id, t.name)).collect::<Vec<_>>().join(", ")
}

fn number(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| n.try_into().ok())
}

pub fn edit(all: &mut Vec<Task>, args: &Value, threads: &[Thread]) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or_default();
    if action == "list" {
        return Ok(listed(all, threads));
    }
    let after = match &args["after"] {
        Value::Null => None,
        v => Some(v.as_array().and_then(|a| a.iter().map(number).collect::<Option<Vec<u32>>>()).ok_or("Give after as a list of task numbers")?),
    };
    if let Some(gone) = after.iter().flatten().find(|id| !all.iter().any(|t| t.id == **id)) {
        return Err(format!("There is no task #{gone} to wait for"));
    }
    let name = args["name"].as_str().map(|n| clip(&squash(n), NAME_CHARS)).filter(|n| !n.is_empty());
    let thread = args["thread"].as_str().map(str::trim);
    if let Some(id) = thread.filter(|id| !id.is_empty() && !threads.iter().any(|t| t.id == *id)) {
        return Err(format!("{id} is not a thread of this project: use an id start_chat gave you"));
    }
    let before = ready(all);
    let id = match action {
        "add" => {
            let name = name.clone().ok_or("Give the task a name")?;
            if all.len() >= MOST_TASKS {
                let old = (0..all.len()).find(|&i| all[i].done && !all.iter().any(|t| !t.done && t.after.contains(&all[i].id)));
                all.remove(old.ok_or_else(|| format!("The list holds at most {MOST_TASKS} open tasks"))?);
            }
            let id = all.iter().map(|t| t.id).max().unwrap_or(0) + 1;
            all.push(Task { id, name, ..Task::default() });
            id
        }
        "update" => number(&args["task"]).filter(|id| all.iter().any(|t| t.id == *id)).ok_or("Give task: the number of a task on the list")?,
        _ => return Err("action must be add, update or list".into()),
    };
    if after.as_ref().is_some_and(|a| circles(all, id, a)) {
        return Err(format!("#{id} cannot wait for {}: that would be a circle, so nothing changed", ids(after.as_deref().unwrap_or_default())));
    }
    if let Some(t) = all.iter_mut().find(|t| t.id == id) {
        t.name = name.unwrap_or_else(|| t.name.clone());
        t.after = after.unwrap_or_else(|| t.after.clone());
        t.thread = thread.map_or_else(|| t.thread.clone(), Into::into);
        t.done = args["done"].as_bool().unwrap_or(t.done);
        t.news = false;
    }
    let state = all.iter().find(|t| t.id == id).map_or(String::new(), |t| spoken(t, all, threads));
    let fresh: Vec<u32> = ready(all).into_iter().filter(|r| *r != id && !before.contains(r)).collect();
    all.iter_mut().filter(|t| fresh.contains(&t.id)).for_each(|t| t.news = false);
    Ok(format!("{state}{}", if fresh.is_empty() { String::new() } else { format!("\nReady now: {}", named(all, &fresh)) }))
}

fn spoken(t: &Task, all: &[Task], threads: &[Thread]) -> String {
    let state = match stand(t, all) {
        Stand::Done => "done".into(),
        Stand::Ready => "ready".into(),
        Stand::Waiting(on) => format!("waits for {}", ids(&on)),
        Stand::Running => format!("taken by {} ({})", t.thread, threads.iter().find(|x| x.id == t.thread).map_or("gone", |x| x.title.as_str())),
    };
    format!("#{} {}: {state}", t.id, t.name)
}

fn listed(all: &[Task], threads: &[Thread]) -> String {
    match all.is_empty() {
        true => "No tasks yet".into(),
        false => all.iter().map(|t| spoken(t, all, threads)).collect::<Vec<_>>().join("\n"),
    }
}

impl Team {
    pub fn open(path: Option<PathBuf>) -> Team {
        let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let read = serde_json::from_str::<Value>(&text);
        if let (Some(p), true) = (&path, read.is_err() && !text.trim().is_empty()) {
            _ = std::fs::copy(p, p.with_extension("broken.json"));
        }
        Team { path, ..Team::load(&read.unwrap_or_default()) }
    }

    pub fn load(v: &Value) -> Team {
        let map = |k: &str| v[k].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>();
        let results = map("results").into_iter().filter_map(|(id, v)| Some((id, Outcome::read(&v, v["at"].as_u64().unwrap_or(0)).ok()?))).collect();
        let task = |v: &Value| Some(Task { id: number(&v["id"])?, name: v["name"].as_str()?.into(), after: v["after"].as_array().into_iter().flatten().filter_map(number).collect(), thread: v["thread"].as_str().unwrap_or_default().into(), done: v["done"] == true, news: v["news"] == true });
        let tasks = map("tasks").into_iter().map(|(folder, v)| (folder, v.as_array().into_iter().flatten().filter_map(task).collect())).collect();
        let called = v["called"].as_array().into_iter().flatten().filter_map(|c| Some((c[0].as_str()?.into(), c[1].as_str()?.into()))).collect();
        Team { results, tasks, called, loops: v["loops"].as_array().into_iter().flatten().filter_map(Loop::load).collect(), ..Team::default() }
    }

    pub fn state(&self) -> Value {
        let results: serde_json::Map<String, Value> = self.results.iter().map(|(id, o)| (id.clone(), o.save())).collect();
        let task = |t: &Task| json!({"id": t.id, "name": t.name, "after": t.after, "thread": t.thread, "done": t.done, "news": t.news});
        let tasks: serde_json::Map<String, Value> = self.tasks.iter().filter(|t| !t.1.is_empty()).map(|(folder, list)| (folder.clone(), list.iter().map(task).collect())).collect();
        json!({"results": results, "loops": self.loops.iter().map(Loop::save).collect::<Vec<_>>(), "tasks": tasks, "called": self.called})
    }

    pub fn started(&mut self, chat: &str, by: &str) {
        self.called.retain(|c| c.0 != chat);
        self.called.push((chat.into(), by.into()));
        let over = self.called.len().saturating_sub(MOST_CALLED);
        self.called.drain(..over);
    }

    pub fn save(&self) {
        let Some(p) = &self.path else { return };
        crate::config::save_whole(p, &self.state().to_string());
    }

    pub fn file(&mut self, chat: &str, o: Outcome) {
        self.forms.insert(chat.into(), Form::Filed);
        self.results.insert(chat.into(), o);
        if self.results.len() > MOST_RESULTS {
            if let Some(old) = self.results.iter().min_by_key(|r| r.1.at).map(|r| r.0.clone()) {
                self.results.remove(&old);
            }
        }
    }

    pub fn filed(&self, chat: &str) -> Option<&Outcome> {
        self.results.get(chat).filter(|_| self.forms.get(chat) == Some(&Form::Filed))
    }

    pub fn live(&self, chat: &str) -> Option<&Loop> {
        self.loops.iter().find(|l| l.state == State::On && l.has(chat))
    }

    pub fn working(&mut self, chat: &str) -> Option<&mut Loop> {
        self.loops.iter_mut().find(|l| l.state == State::On && matches!(l.turn, Turn::Checking | Turn::Fixing) && l.at_work() == chat)
    }

    pub fn due(&self) -> Vec<Loop> {
        self.loops.iter().filter(|l| l.state == State::On && matches!(l.turn, Turn::Faults | Turn::Fixed)).cloned().collect()
    }

    pub fn chats(&self) -> Vec<String> {
        self.loops.iter().filter(|l| l.state == State::On).flat_map(|l| [l.builder.clone(), l.checker.clone()]).collect()
    }

    pub fn begin(&mut self, l: Loop) {
        self.loops.retain(|x| x.builder != l.builder || !x.said.is_empty());
        self.loops.push(l);
    }

    pub fn sent(&mut self, builder: &str) {
        if let Some(l) = self.loops.iter_mut().find(|l| l.state == State::On && l.builder == builder) {
            l.turn = match l.turn {
                Turn::Faults => Turn::Fixing,
                Turn::Fixed => Turn::Checking,
                t => t,
            };
        }
    }

    pub fn halt(&mut self, chat: &str, why: &str) -> bool {
        let mut any = false;
        for l in self.loops.iter_mut().filter(|l| l.state == State::On && l.has(chat)) {
            let who = l.who(chat);
            l.halt(&why.replace("{who}", who));
            any = true;
        }
        any
    }

    pub fn end(&mut self, chat: &str, why: &str, quiet: bool) -> bool {
        let n = self.loops.len();
        let mut any = false;
        for l in self.loops.iter_mut().filter(|l| l.has(chat) && l.state != State::Over) {
            let who = l.who(chat);
            l.end(&why.replace("{who}", who), quiet);
            any = true;
        }
        self.loops.retain(|l| l.state != State::Over || !l.said.is_empty());
        any || n != self.loops.len()
    }

    pub fn resume(&mut self, chat: &str) -> bool {
        let Some(l) = self.loops.iter_mut().rev().find(|l| l.state == State::Halted && l.at_work() == chat) else { return false };
        if l.turn == Turn::Fixing && l.round + MOST_ROUNDS == l.most {
            l.round += 1;
        }
        l.state = State::On;
        true
    }

    pub fn waiting(&self) -> Vec<String> {
        let mut callers: Vec<String> = self.loops.iter().filter(|l| !l.said.is_empty()).map(|l| l.caller.clone()).collect();
        callers.sort();
        callers.dedup();
        callers
    }

    pub fn notes(&self, caller: &str) -> Vec<(String, String)> {
        self.loops.iter().filter(|l| l.caller == caller).flat_map(|l| l.said.clone()).collect()
    }

    pub fn told(&mut self, caller: &str) {
        self.loops.iter_mut().filter(|l| l.caller == caller).for_each(|l| l.said.clear());
        self.loops.retain(|l| l.state != State::Over || !l.said.is_empty());
    }

    pub fn ahead(&mut self, chat: &str, on: bool) {
        match on && matches!(self.forms.get(chat), Some(Form::Wanted | Form::Asked)) {
            true => _ = self.ahead.insert(chat.into()),
            false => _ = self.ahead.remove(chat),
        }
    }

    pub fn step(&mut self, chat: &str, runs: Runs, now: Instant) -> Step {
        let form = self.forms.get(chat).copied().filter(|f| matches!(f, Form::Wanted | Form::Asked));
        if form.is_some() && (runs != Runs::Nothing || self.ahead.contains(chat) || self.held.contains_key(chat)) {
            let h = self.held.entry(chat.into()).or_insert(Hold { since: now, free: None, until: None });
            h.until = match runs {
                Runs::Agent => {
                    (h.since, h.free) = (now, None);
                    None
                }
                Runs::Command => {
                    h.free = None;
                    Some(h.since + SHELL_WAIT)
                }
                Runs::Nothing => Some(*h.free.get_or_insert(now) + TURN_WAIT),
            };
            if h.until.is_none_or(|t| t > now) {
                return Step::Wait;
            }
        }
        self.held.remove(chat);
        self.ahead.remove(chat);
        match form {
            Some(Form::Wanted) => Step::Ask,
            Some(_) => {
                self.forms.insert(chat.into(), Form::Missing);
                Step::Go
            }
            None => Step::Go,
        }
    }

    pub fn wakes(&self) -> Option<Instant> {
        self.held.values().filter_map(|h| h.until).min()
    }

    pub fn relink(&mut self, from: &str, to: &str) -> bool {
        let before = self.state();
        for l in &mut self.loops {
            [&mut l.caller, &mut l.builder, &mut l.checker].into_iter().filter(|id| *id == from).for_each(|id| *id = to.into());
        }
        self.tasks.values_mut().flatten().filter(|t| t.thread == from).for_each(|t| t.thread = to.into());
        if let Some(by) = self.called.iter().find(|c| c.0 == from).map(|c| c.1.clone()) {
            self.started(to, &by);
        }
        self.called.iter_mut().filter(|c| c.1 == from).for_each(|c| c.1 = to.into());
        if let Some(o) = self.results.get(from).cloned() {
            self.results.entry(to.into()).or_insert(o);
        }
        if let Some(f) = self.forms.remove(from) {
            self.forms.insert(to.into(), f);
        }
        if let Some(h) = self.held.remove(from) {
            self.held.insert(to.into(), h);
        }
        before != self.state()
    }

    pub fn forget(&mut self, id: &str) -> bool {
        self.forms.remove(id);
        self.held.remove(id);
        self.ahead.remove(id);
        for l in self.loops.iter_mut().filter(|l| l.caller == id) {
            l.said.clear();
            l.state = State::Over;
        }
        let loops = self.loops.len();
        self.loops.retain(|l| l.caller != id);
        let freed = self.tasks.values_mut().flatten().filter(|t| t.thread == id).map(|t| t.thread.clear()).count();
        let known = self.called.len();
        self.called.retain(|c| c.0 != id);
        self.end(id, "its {who} was deleted", false) | (self.loops.len() < loops) | (self.called.len() < known) | self.results.remove(id).is_some() | (freed > 0)
    }

    pub fn finish(&mut self, thread: &str) -> bool {
        let mut any = false;
        for all in self.tasks.values_mut() {
            let before = ready(all);
            let mine = all.iter_mut().filter(|t| t.thread == thread && !t.done).map(|t| t.done = true).count();
            if mine > 0 {
                let fresh: Vec<u32> = ready(all).into_iter().filter(|r| !before.contains(r)).collect();
                all.iter_mut().filter(|t| fresh.contains(&t.id)).for_each(|t| t.news = true);
                any = true;
            }
        }
        any
    }

    pub fn news(&self, folder: &Path) -> String {
        let all = self.of(folder);
        let open = ready(all);
        let news: Vec<u32> = all.iter().filter(|t| t.news && open.contains(&t.id)).map(|t| t.id).collect();
        if news.is_empty() { String::new() } else { format!("Tasks ready now: {}.", named(all, &news)) }
    }

    pub fn fresh(&mut self, folder: &Path) -> String {
        let said = self.news(folder);
        self.tasks.get_mut(&key(folder)).into_iter().flatten().for_each(|t| t.news = false);
        said
    }

    pub fn of(&self, folder: &Path) -> &[Task] {
        self.tasks.get(&key(folder)).map_or(&[], Vec::as_slice)
    }

    pub fn list(&mut self, folder: &Path) -> &mut Vec<Task> {
        self.tasks.entry(key(folder)).or_default()
    }

    pub fn reply(&self, a: &Agent) -> String {
        let form = self.results.get(&a.id).map_or(String::new(), |o| format!("\n\nThe last result it gave:\n{}", o.said()));
        crate::calls::reply(a) + &form
    }
}

pub fn report(a: &Agent, title: &str, r: &crate::calls::Report, team: &Team) -> (String, String) {
    let (head, body) = crate::calls::report(a, title, r);
    if r.asks || r.stopped {
        return (head, body);
    }
    match (team.filed(&r.chat), team.forms.get(&r.chat)) {
        (Some(o), _) if a.status != crate::agents::Status::Error => {
            let name = body.lines().next().unwrap_or_default();
            (head, format!("{name}\nChat {} gave this result; read_reply shows its last reply.\n{}", r.chat, o.said()))
        }
        (_, Some(Form::Missing)) => (head, body.replacen('\n', &format!("\n{NO_FORM} "), 1)),
        _ => (head, body),
    }
}

fn key(folder: &Path) -> String {
    folder.to_string_lossy().into_owned()
}

pub fn demo() -> Team {
    let mut team = Team::default();
    let Some(p) = crate::agents::demo::projects().into_iter().next() else { return team };
    let task = |id, name: &str, after: &[u32], thread: &str, done| Task { id, name: name.into(), after: after.into(), thread: thread.into(), done, news: false };
    team.tasks.insert(key(&p.folder), vec![
        task(1, "Write the API docs", &[], "demo-old", true),
        task(2, "Add rate limiting to the API", &[1], "demo-0", false),
        task(3, "Fix the flaky checkout test", &[], "demo-1", false),
        task(4, "Tell API users about the new limits, with an example for every client library and what to do when a request is refused", &[2], "", false),
        task(5, "Release 2.4", &[2, 3, 4], "", false),
        task(6, "Clean up the old limiter's settings", &[1], "", false),
    ]);
    team
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(faults: &[&str]) -> Outcome {
        Outcome { commit: "a".repeat(40), faults: faults.iter().map(|f| f.to_string()).collect(), ..Outcome::default() }
    }

    fn seen(commit: &str) -> Look {
        Look { head: commit.repeat(40), commits: vec![format!("{commit} fix")], files: vec!["src/login.rs".into()], dirty: false, known: true }
    }

    fn still() -> Look {
        Look { known: true, ..Look::default() }
    }

    fn begun() -> Team {
        let mut t = Team::default();
        t.begin(Loop::new("lead", "build", "check", "Login page"));
        t.working("check").unwrap().begun("0000000011");
        t
    }

    fn check(t: &mut Team, faults: &[&str]) {
        t.working("check").unwrap().checked(End::Form(&form(faults)), &seen("b"), &still(), Some(&form(&[])));
    }

    fn fix(t: &mut Team, commit: &str) {
        t.sent("build");
        t.working("build").unwrap().fixed(End::Form(&form(&[])), &seen(commit));
        t.sent("build");
    }

    fn heads(t: &mut Team) -> String {
        let said = t.notes("lead").iter().map(|n| n.0.clone()).collect::<Vec<_>>().join("|");
        t.told("lead");
        said
    }

    #[test]
    fn a_clean_check_ends_the_loop_and_faults_go_round_until_the_last_fix_is_checked() {
        let mut t = begun();
        check(&mut t, &[]);
        assert!(t.notes("lead")[0].1.contains("The first check found no faults. Last check on commit 00000000.\nSince the last check: nothing changed"), "{:?}", t.notes("lead"));
        assert_eq!(heads(&mut t), "Check of Login page: no faults left");
        assert!(t.loops.is_empty(), "a finished loop goes once the coordinator is told");

        let mut t = begun();
        check(&mut t, &["the button is cut", "no focus ring"]);
        assert_eq!(t.due().len(), 1);
        let said = t.due()[0].fix_prompt();
        assert!(said.contains("not words from the user") && said.ends_with("1. the button is cut\n2. no focus ring"), "{said}");
        assert_eq!(shown(&said).unwrap(), "Faults from Nova: round 1 of 2, 2 faults to fix");
        assert!(t.notes("lead")[0].1.is_empty(), "one line, not the report");
        assert_eq!(heads(&mut t), "Check of Login page: round 1 of 2, 2 faults went to the builder");
        t.sent("build");
        assert!(t.working("check").is_none(), "only the builder's turn counts now");
        t.working("build").unwrap().fixed(End::Free("I fixed both"), &seen("c"));
        let again = t.due()[0].check_prompt();
        assert!(again.contains("gave no result form") && again.contains("I fixed both") && again.contains("c fix") && again.contains("src/login.rs") && again.contains("no focus ring"), "{again}");
        t.sent("build");
        assert_eq!(t.loops[0].base, "c".repeat(40));
        check(&mut t, &[]);
        assert!(!t.notes("lead")[0].1.contains("## Builder"), "a form from before the last fix is not quoted as current");
        assert!(t.notes("lead")[0].1.contains("No faults left after 1 fix round. Last check on commit cccccccc.\nFixes: 1 commit: b fix\nChanged files: src/login.rs"), "{:?}", t.notes("lead"));
    }

    #[test]
    fn two_rounds_with_faults_left_pause_the_loop_until_the_coordinator_decides() {
        let mut t = begun();
        for round in 1..=MOST_ROUNDS {
            check(&mut t, &["still broken"]);
            assert_eq!(t.loops[0].round, round);
            fix(&mut t, "d");
        }
        t.told("lead");
        check(&mut t, &["still broken"]);
        assert_eq!((t.loops[0].state, t.due().len(), t.live("build").is_some()), (State::Halted, 0, false));
        assert!(t.notes("lead")[0].1.contains("2 rounds are done and 1 fault left:\n1. still broken"), "{:?}", t.notes("lead"));
        assert!(!t.resume("check") && t.resume("build") && t.working("build").is_some(), "a message to the builder goes on");
        assert_eq!(t.loops[0].note(), "fix round 3 of 4");
        t.halt("build", "x");
        let mut again = Team::load(&t.state());
        assert!(again.resume("build") && again.loops[0].round == 3, "only the message after the pause starts a round");
        again.working("build").unwrap().fixed(End::Form(&form(&[])), &seen("e"));
        again.sent("build");
        again.told("lead");
        check(&mut again, &[]);
        assert!(again.notes("lead")[0].1.contains("No faults left after 3 fix rounds") && again.notes("lead")[0].1.contains("## Builder"));
        t.begin(Loop::new("lead", "build", "other", "Login page"));
        t.told("lead");
        t.begin(Loop::new("lead", "build", "third", "Login page"));
        assert_eq!(t.loops.len(), 1, "a new check takes the place of the old one");
    }

    #[test]
    fn a_checker_without_a_form_and_a_builder_who_needs_the_user_halt_the_loop() {
        let mut t = begun();
        t.working("check").unwrap().checked(End::Free("looks good"), &Look::default(), &Look::default(), None);
        assert!(heads(&mut t).contains("the checker gave no result form") && t.loops[0].state == State::Halted);
        assert!(t.resume("check"));
        check(&mut t, &["wrong colour"]);
        t.sent("build");
        let asks = Outcome { needs_user: vec!["which colour?".into()], ..form(&[]) };
        t.working("build").unwrap().fixed(End::Form(&asks), &still());
        assert!(t.notes("lead").last().unwrap().1.contains("needs the user.\nFaults of the last check:\n1. wrong colour\nsend_message to build lets it go on.\nIt asks: which colour?") && t.due().is_empty());
    }

    #[test]
    fn what_was_not_checked_or_needs_the_user_reaches_the_coordinator_and_an_unknown_change_is_not_none() {
        let mut t = begun();
        let found = Outcome { not_checked: vec!["macOS".into()], needs_user: vec!["the colour".into()], ..form(&["cut"]) };
        t.working("check").unwrap().checked(End::Form(&found), &seen("b"), &still(), None);
        assert_eq!(t.notes("lead")[0].1, "# Check of Login page\nNot checked: macOS\nNeeds the user: the colour");
        t.sent("build");
        let asks = Outcome { needs_user: vec!["which colour?".into()], ..form(&[]) };
        t.working("build").unwrap().fixed(End::Form(&asks), &Look::default());
        assert!(t.loops[0].state == State::On && t.due()[0].check_prompt().contains("not known"), "without git nobody knows that nothing changed");
    }

    #[test]
    fn a_deleted_coordinator_ends_its_loops() {
        let mut t = begun();
        t.started("build", "lead");
        t.halt("build", "x");
        assert!(t.forget("lead") && t.loops.is_empty() && t.waiting().is_empty());
        let mut back = Team::load(&t.state());
        assert_eq!(back.called, [("build".to_string(), "lead".to_string())]);
        assert!(back.relink("lead", "lead2") && back.relink("build", "b2") && back.called.contains(&("b2".into(), "lead2".into())));
        assert!(back.forget("b2") && !back.called.iter().any(|c| c.0 == "b2"));
    }

    #[test]
    fn a_stop_a_limit_and_a_resolved_chat_end_the_loop_with_the_reason() {
        let mut t = begun();
        assert!(t.halt("check", "the checker hit a usage limit") && !t.halt("check", "again"));
        assert_eq!(heads(&mut t), "Check of Login page: stopped, the checker hit a usage limit");
        assert!(t.resume("check"));
        assert!(t.end("build", "the user stopped the {who}", false));
        assert_eq!(heads(&mut t), "Check of Login page: stopped, the user stopped the builder");
        assert!(t.loops.is_empty() && !t.resume("build") && !t.end("build", "x", false));
        let mut t = begun();
        assert!(t.end("check", "resolved", true) && t.loops.is_empty(), "the coordinator's own resolve needs no message");
    }

    #[test]
    fn a_restart_keeps_the_round_the_result_and_the_tasks_and_says_the_loop_stopped() {
        let mut t = begun();
        check(&mut t, &["cut"]);
        t.told("lead");
        t.sent("build");
        t.file("build", Outcome { tests: vec![Test { name: "cargo test".into(), passed: true, system: "windows".into() }], at: 5, ..form(&[]) });
        edit(t.list(Path::new("/w")), &json!({"action": "add", "name": "Docs"}), &[]).unwrap();
        let mut back = Team::load(&serde_json::from_str(&t.state().to_string()).unwrap());
        assert_eq!((back.results.clone(), back.of(Path::new("/w")).to_vec()), (t.results.clone(), t.of(Path::new("/w")).to_vec()));
        assert_eq!((back.loops[0].round, back.loops[0].turn, back.loops[0].state), (1, Turn::Fixing, State::Halted));
        assert_eq!(heads(&mut back), "Check of Login page: stopped, Nova closed while it ran");
        assert!(back.resume("build") && back.working("build").is_some());
        assert!(back.relink("build", "new") && back.loops[0].builder == "new" && back.results.contains_key("new"));
        for old in [json!(null), json!({}), json!({"loops": [{"caller": "a"}], "tasks": {"/w": [{"id": "x"}]}, "results": {"a": {"commit": 5}}})] {
            let t = Team::load(&old);
            assert!(t.loops.is_empty() && t.results.is_empty() && t.of(Path::new("/w")).is_empty(), "an old or damaged file still opens");
        }
    }

    #[test]
    fn a_result_form_is_checked_before_it_counts() {
        let good = json!({"commit": "HEAD", "tests": [{"name": "cargo  test", "result": "passed", "system": "windows"}, {"name": "clippy", "result": "failed", "system": ""}], "faults": ["a\nb"], "not_checked": ["dark theme"], "needs_user": []});
        let mut o = Outcome::read(&good, 9).unwrap();
        assert_eq!((o.faults[0].as_str(), o.tests[0].name.as_str(), o.tests[1].system.as_str()), ("a b", "cargo test", std::env::consts::OS));
        (o.commit, o.tests[1].system) = ("1234567890".into(), "linux".into());
        assert_eq!(o.line("Login\npage"), "Result of Login page @12345678: 1 fault; not checked: dark theme; failed on linux: clippy; passed on windows: cargo test");
        let long = Outcome { faults: Vec::new(), needs_user: vec!["the colour".into()], not_checked: vec!["x".repeat(300)], tests: vec![Test { name: "y".repeat(300), passed: true, system: "linux".into() }], ..o.clone() };
        let cut: String = long.line("Login").chars().take(279).collect();
        assert!(cut.contains("not checked: xx") && cut.contains("needs the user: the colour") && cut.contains("passed on linux"), "{cut}");
        assert_eq!(o.said(), "Commit: 12345678\nTests: failed on linux: clippy; passed on windows: cargo test\nFaults:\n1. a b\nNot checked: dark theme");
        let with = |k: &str, v: Value| {
            let mut bad = good.clone();
            bad[k] = v;
            Outcome::read(&bad, 0)
        };
        assert!(with("commit", "--all".into()).is_err() && with("commit", "main; rm".into()).is_err() && with("commit", "".into()).is_ok());
        assert!(with("faults", Value::Null).is_err() && with("faults", "none".into()).is_err() && with("faults", json!([1])).is_err(), "a missing list is not a clean check");
        assert!(with("tests", json!([{"name": "x", "result": "maybe"}])).is_err());
        assert!(harmless(TASKS, &json!({"action": "add", "name": "x", "after": [1]})) && !harmless(TASKS, &json!({"action": "add", "command": "x"})) && !harmless(TASKS, &json!({})));
        assert!(harmless(RESULT, &good) && !harmless(RESULT, &json!({"command": "x"})));
        let names = |lead, thread| tools_for(lead, thread).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((names(false, false).len(), names(false, true), names(true, false)), (0, vec![RESULT.to_string()], vec![TASKS.to_string()]));
    }

    #[test]
    fn a_result_names_a_commit_that_exists_and_replaces_the_threads_older_entry() {
        let dir = std::env::temp_dir().join(format!("nova-team-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| git::output(&dir, "git", &[&["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"], args].concat()).unwrap();
        git(&["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "1").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-q", "-m", "one"]);
        let first = look(&dir, "");
        assert_eq!((first.head.len(), first.none(), first.dirty), (40, false, false));
        std::fs::write(dir.join("new.txt"), "1").unwrap();
        assert!(look(&dir, "").dirty && Outcome { commit: "HEAD".into(), ..Outcome::default() }.verify(&dir).unwrap().dirty, "a new file that was never added counts");
        std::fs::remove_file(dir.join("new.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "2").unwrap();
        let o = Outcome { commit: "HEAD".into(), ..Outcome::default() }.verify(&dir).unwrap();
        assert_eq!((o.commit.as_str(), o.dirty), (first.head.as_str(), true), "tests on uncommitted changes are marked");
        git(&["commit", "-q", "-am", "two"]);
        let last = look(&dir, &first.head);
        assert!(last.commits.len() == 1 && last.commits[0].ends_with("two") && last.files == ["a.txt"], "{last:?}");
        assert!(Outcome { commit: "deadbeef".into(), ..Outcome::default() }.verify(&dir).unwrap_err().contains("There is no commit deadbeef"));
        let shared = dir.join("shared");
        record(&shared, "Login page", &o, "claude-haiku-5-5", 100);
        record(&shared, "Login page", &Outcome { commit: last.head.clone(), ..Outcome::default() }, "", 200);
        record(&shared, "Login page", &Outcome { commit: last.head.clone(), faults: vec!["x".into()], ..Outcome::default() }, "", 300);
        let all = crate::context::entries(&shared, "tests");
        assert!(all[2].retired.is_none(), "what passed on the same commit still counts");
        assert!(all.len() == 3 && all[0].retired.is_some() && all[1].retired.is_none() && all[1].text.starts_with(&format!("Result of Login page @{}: ", short(&last.head))), "{all:?}");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_report_shows_the_form_and_marks_a_reply_without_one() {
        use crate::agents::{AgentEvent as E, Message, Source, Store};
        let mut store = Store::default();
        store.apply("build", E::Init { source: Source::Spawned, folder: "work".into(), model: "claude-haiku-5-5".into(), mode: "auto".into() });
        store.apply("build", E::Text(Message { text: "long story".into(), ..Default::default() }));
        let r = crate::calls::Report { caller: "lead".into(), chat: "build".into(), asks: false, stopped: false, at: std::time::Instant::now() };
        let mut team = Team::default();
        let said = |team: &Team, store: &Store| report(store.get("build").unwrap(), "Login page", &r, team).1;
        assert!(said(&team, &store).contains("long story") && !said(&team, &store).contains(NO_FORM));
        team.file("build", form(&["cut"]));
        assert_eq!(said(&team, &store), "# Login page\nChat build gave this result; read_reply shows its last reply.\nCommit: aaaaaaaa\nTests: none ran\nFaults:\n1. cut");
        assert!(team.reply(store.get("build").unwrap()).contains("long story") && team.reply(store.get("build").unwrap()).contains("1. cut"));
        team.forms.insert("build".into(), Form::Missing);
        assert!(said(&team, &store).starts_with(&format!("# Login page\n{NO_FORM} Chat build")) && said(&team, &store).contains("long story"));
        assert!(!long(store.get("build").unwrap()));
        store.apply("build", E::Text(Message { text: "Conversation compacted · auto".into(), marker: true, ..Default::default() }));
        assert!(long(store.get("build").unwrap()), "a compacted builder gets a fresh chat");
        let mut l = Loop::new("lead", "build", "check", "Login page");
        (l.round, l.faults) = (1, vec!["cut".into()]);
        let fresh = l.fresh_prompt("Build the login page", team.results.get("build"));
        assert!(fresh.contains("Build the login page") && fresh.contains("Commit: aaaaaaaa") && fresh.ends_with("1. cut") && shown(&fresh).unwrap().starts_with("Fresh chat from Nova: it takes over from chat build"), "{fresh}");
        assert!(shown(&ask()).is_some() && shown("Faults from Nova: my own words\nhi").is_none());
    }

    fn wanted() -> (Team, Instant) {
        let mut t = Team::default();
        t.forms.insert("build".into(), Form::Wanted);
        (t, Instant::now())
    }

    fn secs(n: u64) -> std::time::Duration {
        std::time::Duration::from_secs(n)
    }

    #[test]
    fn a_form_filed_after_a_command_ends_the_hold() {
        let (mut t, at) = wanted();
        assert_eq!(t.step("build", Runs::Command, at), Step::Wait);
        assert_eq!(t.step("build", Runs::Command, at + secs(90)), Step::Wait);
        t.file("build", form(&[]));
        assert_eq!((t.step("build", Runs::Command, at + secs(91)), t.wakes()), (Step::Go, None));
        assert!(t.filed("build").is_some());
    }

    #[test]
    fn a_command_that_ends_without_a_form_brings_one_ask() {
        let (mut t, at) = wanted();
        assert_eq!(t.step("build", Runs::Command, at), Step::Wait);
        assert_eq!(t.step("build", Runs::Nothing, at + secs(90)), Step::Wait);
        assert_eq!(t.wakes(), Some(at + secs(90) + TURN_WAIT), "one deadline, from the end of the command");
        assert_eq!(t.step("build", Runs::Nothing, at + secs(100)), Step::Wait);
        assert_eq!((t.step("build", Runs::Nothing, at + secs(105)), t.wakes()), (Step::Ask, None));
        t.forms.insert("build".into(), Form::Asked);
        assert_eq!(t.step("build", Runs::Nothing, at + secs(120)), Step::Go);
        assert_eq!(t.forms["build"], Form::Missing);
    }

    #[test]
    fn a_command_that_never_ends_holds_for_a_while_only_and_an_agent_for_as_long_as_it_runs() {
        let (mut t, at) = wanted();
        assert_eq!(t.step("build", Runs::Command, at), Step::Wait);
        assert_eq!(t.wakes(), Some(at + SHELL_WAIT));
        let asked = at + SHELL_WAIT;
        assert_eq!(t.step("build", Runs::Command, asked), Step::Ask);
        t.forms.insert("build".into(), Form::Asked);
        assert_eq!(t.step("build", Runs::Command, asked + secs(5)), Step::Wait);
        assert_eq!(t.step("build", Runs::Command, asked + secs(5) + SHELL_WAIT), Step::Go);
        assert_eq!((t.forms["build"], t.wakes()), (Form::Missing, None));

        let (mut t, at) = wanted();
        assert_eq!((t.step("build", Runs::Agent, at), t.wakes()), (Step::Wait, None));
        assert_eq!(t.step("build", Runs::Agent, at + SHELL_WAIT * 3), Step::Wait);
        assert_eq!(t.step("build", Runs::Nothing, at + SHELL_WAIT * 3 + secs(1)), Step::Wait);
    }

    #[test]
    fn a_turn_that_starts_5_s_after_the_command_ends_comes_before_the_ask() {
        for runs in [Runs::Command, Runs::Agent] {
            let (mut t, at) = wanted();
            assert_eq!(t.step("build", runs, at), Step::Wait);
            assert_eq!(t.step("build", Runs::Nothing, at + secs(60)), Step::Wait);
            assert_eq!(t.step("build", Runs::Nothing, at + secs(65)), Step::Wait, "still held as the turn starts");
            t.held.remove("build");
            t.file("build", form(&[]));
            assert_eq!(t.step("build", Runs::Nothing, at + secs(200)), Step::Go);
            assert!(t.filed("build").is_some());
        }
        let (mut t, at) = wanted();
        t.ahead("build", true);
        assert_eq!(t.step("build", Runs::Nothing, at), Step::Wait, "the command ended during the turn");
        t.held.remove("build");
        t.ahead("build", false);
        assert_eq!(t.step("build", Runs::Nothing, at + secs(5)), Step::Ask, "nothing to wait for");
    }

    #[test]
    fn a_task_waits_becomes_ready_and_never_waits_in_a_circle() {
        let threads = [Thread { id: "t".into(), title: "Limiter".into(), resolved: false }];
        let mut team = Team::default();
        let at = Path::new("/w");
        let act = |team: &mut Team, v: Value| edit(team.list(at), &v, &threads);
        assert_eq!(act(&mut team, json!({"action": "list"})).unwrap(), "No tasks yet");
        assert_eq!(act(&mut team, json!({"action": "add", "name": "Limiter"})).unwrap(), "#1 Limiter: ready");
        assert_eq!(act(&mut team, json!({"action": "add", "name": "Docs", "after": [1]})).unwrap(), "#2 Docs: waits for #1");
        assert_eq!(act(&mut team, json!({"action": "add", "name": "Release", "after": [1, 2]})).unwrap(), "#3 Release: waits for #1, #2");
        assert!(act(&mut team, json!({"action": "update", "task": 1, "after": [3], "name": "x"})).unwrap_err().contains("circle"));
        assert!(act(&mut team, json!({"action": "update", "task": 2, "after": [2]})).unwrap_err().contains("circle"));
        assert!(act(&mut team, json!({"action": "add", "name": "x", "after": [9]})).is_err() && act(&mut team, json!({"action": "add"})).is_err() && act(&mut team, json!({"action": "update", "task": 9})).is_err());
        assert!(act(&mut team, json!({"action": "update", "task": 1, "thread": "nobody"})).is_err());
        assert_eq!((team.of(at).len(), team.of(at)[0].name.as_str()), (3, "Limiter"), "a refused change leaves the list alone");
        assert_eq!(act(&mut team, json!({"action": "update", "task": 1, "thread": "t"})).unwrap(), "#1 Limiter: taken by t (Limiter)");
        assert!(team.finish("t") && !team.finish("t"));
        assert_eq!((team.news(at), team.fresh(at)), ("Tasks ready now: #2 Docs.".into(), "Tasks ready now: #2 Docs.".into()));
        assert_eq!(team.fresh(at), "", "told once");
        assert_eq!(act(&mut team, json!({"action": "update", "task": 2, "done": true})).unwrap(), "#2 Docs: done\nReady now: #3 Release");
    }
}
