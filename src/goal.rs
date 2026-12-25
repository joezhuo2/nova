use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const TOOL: &str = "goal_report";
pub const MOST_ROUNDS: u32 = 25;
pub const HOW: &str = "Say what done means: /goal all tests pass";
pub const CLEAR: &str = "clear";
const SAME: u32 = 3;
const KEPT: usize = 100;
const CHARS: usize = 4_000;
pub const LONG: &str = "A goal can have at most 4,000 characters: put the details in a file";
const DETAIL: usize = 600;
pub const SHELL_WAIT: Duration = Duration::from_secs(600);
pub const TURN_WAIT: Duration = Duration::from_secs(15);
const DOUBLE: Duration = Duration::from_millis(500);
const LEAD: &str = "Goal from Nova: ";
const OPEN: &str = "\nNova wrote this message to keep the chat working on the goal the user set.\n\n";
const FROM: &str = "<goal>\n";
const TO: &str = "\n</goal>\n";
const SET: &str = "set";
const MARK: &str = "NOVA GOAL ";
const RULES: &str = "Before you end your turn, check your work against the goal with real evidence: run it, read the output, measure. Do not trust what you remember.
Then call the goal_report tool of the nova MCP server once, with code {code} and state met (detail: the evidence), not_met (detail: what is left) or needs_user (detail: the decision only the user can make).
Only if you do not have that tool, end your reply with one line of its own, not in a quote or a code block, in this form: NOVA GOAL {code}: met | what proves it. Use not_met or needs_user in place of met when they fit.
Never weaken the goal or the checks to reach it.";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Edit,
    Pause,
    Resume,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Working,
    Met,
    Asks,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Met,
    Left,
    Asks,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub verdict: Verdict,
    pub text: String,
    pub at: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub busy: bool,
    pub asks: bool,
    pub agents: bool,
    pub shells: bool,
    pub queued: bool,
    pub held: bool,
    pub failed: bool,
    pub limited: bool,
    pub resets: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Resets,
    Stays,
}

impl Limit {
    pub fn of(until: Option<u64>, failed: bool, waiting: bool, now: u64) -> Option<Limit> {
        let until = until.filter(|u| *u > now || failed)?;
        Some(if waiting && until != u64::MAX { Limit::Resets } else { Limit::Stays })
    }
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Wait,
    Send(String),
    Rest,
}

#[derive(Clone, Debug)]
pub struct Goal {
    pub text: String,
    pub state: State,
    pub why: String,
    pub rounds: Vec<Round>,
    pub at: Option<usize>,
    pub limit: bool,
    told: Option<String>,
    code: Option<String>,
    report: Option<(Verdict, String)>,
    due: Option<Instant>,
    hold: Option<Instant>,
    expects: bool,
    pressed: Option<Instant>,
    ours: bool,
    fresh: bool,
    pub typed: bool,
    news: bool,
    nudged: bool,
    run: u32,
    same: u32,
}

fn clip(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((i, _)) => format!("{}…", text[..i].trim_end()),
        None => text.into(),
    }
}

fn words(text: &str) -> std::collections::BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn alike(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let numbers = |s: &std::collections::BTreeSet<String>| s.iter().filter(|w| w.chars().any(|c| c.is_ascii_digit())).cloned().collect::<Vec<_>>();
    numbers(&a) == numbers(&b) && a.intersection(&b).count() * 5 >= a.union(&b).count() * 4
}

fn verdict(state: &str) -> Option<Verdict> {
    match state.trim().to_lowercase().replace([' ', '-'], "_").as_str() {
        "met" => Some(Verdict::Met),
        "not_met" => Some(Verdict::Left),
        "needs_user" => Some(Verdict::Asks),
        _ => None,
    }
}

fn code() -> String {
    crate::agents::driver::uuid()[..8].into()
}

fn message(head: &str, body: &str, goal: &str, code: &str) -> String {
    format!("{LEAD}{head}{OPEN}{body}\n\n{FROM}{goal}{TO}\n{}", RULES.replace("{code}", code))
}

pub fn long(text: &str) -> bool {
    text.trim().chars().nth(CHARS).is_some()
}

pub fn start(text: &str) -> String {
    message(SET, "The user set a goal for this chat. Start on it now and keep working until it is met.", text.trim(), &code())
}

pub fn is(prompt: &str) -> bool {
    prompt.strip_prefix(LEAD).and_then(|p| p.split_once('\n')).is_some_and(|(head, _)| prompt[LEAD.len() + head.len()..].starts_with(OPEN))
}

pub fn of(prompt: &str) -> Option<&str> {
    let body = prompt.strip_prefix(LEAD)?.strip_prefix(SET)?.strip_prefix(OPEN)?;
    Some(&body[body.find(FROM)? + FROM.len()..body.rfind(TO)?])
}

pub fn shown(prompt: &str) -> Option<String> {
    let head = prompt.lines().next().filter(|_| is(prompt))?;
    Some(of(prompt).map_or_else(|| head.into(), |text| format!("/goal {text}")))
}

pub fn asked(prompt: &str) -> Option<String> {
    let text = prompt.strip_prefix("/goal")?.strip_prefix(char::is_whitespace)?.trim();
    (!text.is_empty() && text != CLEAR).then(|| start(text))
}

pub fn command(text: &str) -> Option<&str> {
    text.strip_prefix("/goal").filter(|r| r.is_empty() || r.starts_with(char::is_whitespace))
}

pub fn unstarted(goals: &mut HashMap<String, Goal>, id: &str, typed: bool) -> Option<String> {
    let g = goals.get_mut(id)?;
    let said = typed.then(|| format!("/goal {}", g.text));
    if typed && g.rounds.is_empty() {
        goals.remove(id);
        return said;
    }
    g.halt("the agent could not start");
    g.code = None;
    if typed {
        g.told = None;
    }
    said
}

pub fn pinned(prompt: &str, pins: &str) -> Option<String> {
    (is(prompt) && !pins.is_empty()).then(|| prompt.replacen(OPEN, &format!("{OPEN}{}\n\n", pins.trim_end()), 1))
}

pub fn ours(shown: &str) -> bool {
    shown.starts_with(LEAD) && !shown.contains('\n')
}

fn own_lines(reply: &str) -> impl Iterator<Item = &str> {
    let mut fence: Option<(char, usize)> = None;
    reply.lines().filter(move |l| {
        let t = l.trim();
        let run = |c: char| t.chars().take_while(|x| *x == c).count();
        if let Some((c, n)) = fence {
            if run(c) >= n && t.chars().all(|x| x == c) {
                fence = None;
            }
            return false;
        }
        fence = ['`', '~'].into_iter().map(|c| (c, run(c))).find(|f| f.1 >= 3);
        fence.is_none() && !l.starts_with("    ") && !l.starts_with('\t')
    })
}

pub fn marked(reply: &str, code: &str) -> Option<(Verdict, String)> {
    let head = format!("{MARK}{code}:");
    let line = own_lines(reply).filter_map(|l| {
        let l = l.trim().trim_start_matches(['*', '`']);
        l.get(..head.len()).filter(|h| h.eq_ignore_ascii_case(&head)).map(|_| &l[head.len()..])
    });
    let line = line.last()?;
    let (state, detail) = line.split_once('|')?;
    let clean = |s: &str| s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '`')).to_string();
    let (state, detail) = (verdict(&clean(state))?, clip(&clean(detail), DETAIL));
    (!detail.is_empty()).then_some((state, detail))
}

pub fn tool() -> Value {
    json!({
        "name": TOOL,
        "description": "Tell Nova how the work stands against the goal the user set for this chat. Call it once before you end a turn, after checking with real evidence. Only the chat's main agent calls this, never a subagent, and only while a goal is set.",
        "inputSchema": {"type": "object", "properties": {
            "code": {"type": "string", "description": "The code in Nova's latest message about the goal"},
            "state": {"type": "string", "enum": ["met", "not_met", "needs_user"], "description": "met: every part of the goal holds. not_met: something is left. needs_user: only the user can decide how to go on"},
            "detail": {"type": "string", "description": "met: the evidence, such as the command and its result. not_met: what is left. needs_user: the question for the user"}
        }, "required": ["code", "state", "detail"]},
        "annotations": {"readOnlyHint": true}
    })
}

pub fn harmless(input: &Value) -> bool {
    input.as_object().is_some_and(|o| o.iter().all(|(k, v)| matches!(k.as_str(), "code" | "state" | "detail") && v.is_string()))
}

pub fn follow(goals: &mut HashMap<String, Goal>, from: &str, to: &str) -> bool {
    if goals.contains_key(to) {
        return false;
    }
    let Some(mut g) = goals.remove(from) else { return false };
    g.moved();
    goals.insert(to.into(), g);
    true
}

impl Goal {
    pub fn new(text: &str) -> Goal {
        Goal { text: text.trim().into(), state: State::Working, why: String::new(), rounds: Vec::new(), at: None, limit: false, told: None, code: None, report: None, due: None, hold: None, expects: false, pressed: None, ours: false, fresh: false, typed: false, news: false, nudged: false, run: 0, same: 0 }
    }

    pub fn begun(prompt: &str) -> Option<Goal> {
        let text = of(prompt)?;
        let code = prompt[prompt.rfind(TO)?..].split_once(MARK)?.1.split_once(':')?.0;
        Some(Goal { told: Some(text.into()), code: Some(code.into()), ours: true, ..Goal::new(text) })
    }

    pub fn working(&self) -> bool {
        self.state == State::Working
    }

    pub fn is_due(&self) -> bool {
        self.working() && self.due.is_some()
    }

    pub fn ready(&mut self) {
        self.fresh = false;
        self.due.get_or_insert_with(Instant::now);
        if self.expects {
            self.expect();
        }
    }

    pub fn expect(&mut self) {
        (self.expects, self.hold) = (true, Instant::now().checked_add(TURN_WAIT));
    }

    pub fn took(&mut self) {
        (self.expects, self.hold) = (false, None);
    }

    pub fn press(&mut self) -> bool {
        let again = self.pressed.is_some_and(|t| t.elapsed() < DOUBLE);
        if !again {
            self.pressed = Some(Instant::now());
        }
        !again
    }

    pub fn loud(&self) -> bool {
        self.news && !self.working()
    }

    pub fn push(&mut self) {
        self.ready();
        self.fresh = true;
    }

    pub fn sent(&mut self, at: Option<usize>) {
        (self.ours, self.at) = (true, at);
    }

    pub fn news(&mut self) -> Option<(crate::toast::Kind, &'static str, &str)> {
        let (kind, what) = match self.state {
            State::Met => (crate::toast::Kind::Finished, "Goal met"),
            State::Asks => (crate::toast::Kind::Question, "The goal needs your decision"),
            State::Paused => (crate::toast::Kind::Question, "Goal paused"),
            State::Working => return None,
        };
        std::mem::take(&mut self.news).then_some((kind, what, self.why.as_str()))
    }

    fn go(&mut self) {
        (self.state, self.limit, self.news, self.nudged, self.run, self.same) = (State::Working, false, false, false, 0, 0);
        self.why.clear();
    }

    pub fn resume(&mut self) {
        if !self.working() {
            (self.report, self.ours) = (None, false);
            self.go();
        }
    }

    pub fn edit(&mut self, text: &str) {
        let text = text.trim();
        if text != self.text {
            (self.text, self.report) = (text.into(), None);
            (self.nudged, self.run, self.same) = (false, 0, 0);
        }
        self.resume();
    }

    pub fn halt(&mut self, why: &str) {
        if self.working() {
            (self.state, self.why, self.due, self.report) = (State::Paused, why.into(), None, None);
        }
    }

    #[cfg(test)]
    pub fn lapse(&mut self) {
        self.halt("no report from the agent");
        self.news = true;
    }

    pub fn asked(&mut self) {
        (self.ours, self.due) = (false, None);
    }

    pub fn answered(&mut self) {
        if self.state == State::Asks {
            self.resume();
        }
    }

    pub fn moved(&mut self) {
        self.asked();
        self.took();
        if self.limit {
            self.go();
        }
    }

    pub fn report(&mut self, args: &Value) -> Result<String, String> {
        if !self.working() {
            return Err("The goal is not running now, so there is nothing to report".into());
        }
        let state = args["state"].as_str().and_then(verdict).ok_or("Give state as met, not_met or needs_user")?;
        let detail = clip(args["detail"].as_str().unwrap_or_default(), DETAIL);
        if detail.is_empty() {
            return Err("Say in detail what proves it, what is left, or what the user must decide".into());
        }
        let told = self.told.as_ref() == Some(&self.text);
        if !told || self.code.is_none() || args["code"].as_str().map(str::trim) != self.code.as_deref() {
            let now = self.code.take().filter(|_| told).unwrap_or_else(code);
            let said = format!("This report is not about the goal as it stands now. Check your work against it and report again with code {now}:\n{FROM}{}{TO}", self.text);
            (self.told, self.code) = (Some(self.text.clone()), Some(now));
            return Err(said);
        }
        self.report = Some((state, detail));
        Ok(match state {
            Verdict::Met => "Noted. Tell the user briefly what you did and what proves it, then end your turn",
            Verdict::Left => "Noted. Carry on with what is left, or end your turn and Nova sends you on",
            Verdict::Asks => "Noted. Ask the user in your reply, then end your turn: Nova waits for the answer",
        }
        .into())
    }

    fn keep(&mut self, verdict: Verdict, text: String) {
        self.rounds.push(Round { verdict, text, at: self.at.take() });
        let over = self.rounds.len().saturating_sub(KEPT);
        self.rounds.drain(..over);
    }

    pub fn next(&mut self, seen: Seen, reply: &str) -> Next {
        let Some(due) = self.due.filter(|_| self.working()) else { return Next::Rest };
        if seen.busy || seen.asks || seen.held {
            return Next::Wait;
        }
        if seen.limited && seen.resets && !self.fresh {
            return Next::Wait;
        }
        if seen.limited && !self.fresh {
            self.halt("usage limit reached");
            self.limit = true;
            return Next::Rest;
        }
        if seen.failed && !self.fresh {
            self.halt("stopped with an error");
            return Next::Rest;
        }
        let current = self.told.as_ref() == Some(&self.text);
        if let Some(code) = self.code.as_ref().filter(|_| current && !self.fresh) {
            self.report = marked(reply, code).or(self.report.take());
        }
        if let Some((v @ (Verdict::Met | Verdict::Asks), said)) = self.report.clone() {
            (self.state, self.why, self.due, self.report) = (if v == Verdict::Met { State::Met } else { State::Asks }, said.clone(), None, None);
            self.keep(v, said);
            (self.news, self.code) = (true, None);
            return Next::Rest;
        }
        if self.hold.is_some_and(|h| h > Instant::now()) || seen.queued || seen.agents || (seen.shells && current && !self.fresh && due.elapsed() < SHELL_WAIT) {
            return Next::Wait;
        }
        let was = self.told.replace(self.text.clone());
        let (head, body) = match (self.report.take(), was) {
            (_, None) => (SET.to_string(), "The user set a goal for this chat. Start on it now and keep working until it is met.".to_string()),
            (_, Some(old)) if !current => ("the goal changed".into(), format!("The user changed the goal. The old one no longer counts:\n<old_goal>\n{old}\n</old_goal>\nWork on the new one from here.")),
            (Some((_, left)), _) => {
                if !self.ours {
                    self.code = None;
                    return self.on(format!("round {}", self.round()), format!("The goal is not met yet. You said this is left: {left}\nCarry on with it."));
                }
                self.same = if self.rounds.last().is_some_and(|r| r.verdict == Verdict::Left && alike(&r.text, &left)) { self.same + 1 } else { 1 };
                (self.run, self.nudged) = (self.run + 1, false);
                self.keep(Verdict::Left, left.clone());
                self.code = None;
                if self.same >= SAME {
                    self.halt(&format!("same work left {SAME} rounds in a row"));
                    self.news = true;
                    return Next::Rest;
                }
                if self.run >= MOST_ROUNDS {
                    self.halt(&format!("{MOST_ROUNDS} rounds without meeting it"));
                    self.news = true;
                    return Next::Rest;
                }
                (format!("round {}", self.round()), format!("The goal is not met yet. You said this is left: {left}\nCarry on with it. If your last way did not work, try another."))
            }
            (None, _) if self.ours && self.nudged => {
                self.halt("no report from the agent");
                self.news = true;
                return Next::Rest;
            }
            (None, _) if self.ours => {
                self.nudged = true;
                ("no report yet".into(), "Your turn ended without a report on the goal. Check the work now and report. If something is left, carry on with it first.".into())
            }
            (None, _) => (format!("round {}", self.round()), "The goal still stands. Carry on with it from where the work is now.".into()),
        };
        self.on(head, body)
    }

    fn on(&mut self, head: String, body: String) -> Next {
        let code = code();
        let said = message(&head, &body, &self.text, &code);
        (self.due, self.ours, self.fresh, self.code) = (None, true, false, Some(code));
        Next::Send(said)
    }

    pub fn round(&self) -> usize {
        self.rounds.len() + 1
    }

    pub fn save(&self) -> Value {
        let word = |v: Verdict| match v {
            Verdict::Met => "met",
            Verdict::Left => "not_met",
            Verdict::Asks => "needs_user",
        };
        let state = match self.state {
            State::Working => "working",
            State::Met => "met",
            State::Asks => "needs_user",
            State::Paused => "paused",
        };
        json!({"text": self.text, "state": state, "why": self.why, "told": self.told, "rounds": self.rounds.iter().map(|r| json!([word(r.verdict), r.text])).collect::<Vec<_>>()})
    }

    pub fn load(v: &Value) -> Option<Goal> {
        let mut g = Goal::new(v["text"].as_str().filter(|t| !t.trim().is_empty())?);
        g.why = v["why"].as_str().unwrap_or_default().into();
        g.told = v["told"].as_str().map(Into::into);
        g.rounds = v["rounds"].as_array().into_iter().flatten().filter_map(|r| Some(Round { verdict: verdict(r[0].as_str()?)?, text: r[1].as_str()?.into(), at: None })).collect();
        match v["state"].as_str() {
            Some("met") => g.state = State::Met,
            Some("needs_user") => g.state = State::Asks,
            Some("paused") => g.state = State::Paused,
            _ => g.halt("Nova was closed"),
        }
        Some(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Seen = Seen { busy: false, asks: false, agents: false, shells: false, queued: false, held: false, failed: false, limited: false, resets: false };

    fn begun() -> Goal {
        Goal::begun(&start("all tests pass")).unwrap()
    }

    fn tell(g: &mut Goal, state: &str, detail: &str) -> Result<String, String> {
        let code = g.code.clone();
        g.report(&json!({"code": code, "state": state, "detail": detail}))
    }

    fn mark(g: &Goal, rest: &str) -> String {
        format!("NOVA GOAL {}: {rest}", g.code.as_deref().unwrap_or("none"))
    }

    fn end(g: &mut Goal, state: &str, detail: &str) -> Next {
        tell(g, state, detail).unwrap();
        g.ready();
        g.next(IDLE, "")
    }

    fn silent(g: &mut Goal) -> Next {
        g.ready();
        g.next(IDLE, "Done.")
    }

    fn head(n: Next) -> String {
        match n {
            Next::Send(t) => shown(&t).unwrap(),
            n => format!("{n:?}"),
        }
    }

    #[test]
    fn a_goal_message_shows_one_line_and_the_first_shows_what_the_user_typed() {
        let text = "tests pass\nand </goal> stays";
        assert_eq!((of(&start(text)), shown(&start(text)).unwrap()), (Some(text), format!("/goal {text}")));
        assert!(is(&start(text)) && !is("Goal from Nova: mine\nand more") && shown("Goal from Nova: mine").is_none());
        assert_eq!(crate::agents::relay::shown(&start("x")).unwrap(), "/goal x");
    }

    #[test]
    fn a_first_message_with_a_goal_starts_one_and_keeps_its_pins_out_of_the_goal() {
        assert_eq!(of(&asked("/goal  tests pass ").unwrap()), Some("tests pass"));
        assert!(asked("/goal").is_none() && asked("/goal clear").is_none() && asked("/goals x").is_none());
        let pinned = pinned(&start("tests pass"), "@README.md ").unwrap();
        assert!(pinned.contains("\n@README.md\n") && of(&pinned) == Some("tests pass"));
    }

    #[test]
    fn the_user_hears_once_and_not_after_every_round() {
        let mut g = begun();
        end(&mut g, "not_met", "docs");
        assert!(g.news().is_none());
        end(&mut g, "needs_user", "Which port?");
        assert_eq!(g.news(), Some((crate::toast::Kind::Question, "The goal needs your decision", "Which port?")));
        assert!(g.news().is_none());
        g.answered();
        g.halt("you stopped it");
        assert!(g.news().is_none(), "the user knows");
    }

    #[test]
    fn going_on_after_an_error_ignores_the_old_error_only() {
        let mut g = begun();
        let failed = Seen { failed: true, ..IDLE };
        g.ready();
        g.next(failed, "");
        g.resume();
        g.push();
        assert!(matches!(g.next(failed, ""), Next::Send(_)));
        g.ready();
        assert_eq!((g.next(failed, ""), g.state), (Next::Rest, State::Paused));
    }

    #[test]
    fn rounds_go_on_until_the_agent_reports_met_with_evidence() {
        let mut g = begun();
        assert_eq!(head(end(&mut g, "not_met", "4 tests fail")), "Goal from Nova: round 2");
        assert_eq!(head(end(&mut g, "not_met", "1 test fails")), "Goal from Nova: round 3");
        assert!(tell(&mut g, "met", " ").is_err(), "met needs evidence");
        assert_eq!(end(&mut g, "met", "cargo test: 90 passed"), Next::Rest);
        assert_eq!((g.state, g.why.as_str(), g.rounds.len()), (State::Met, "cargo test: 90 passed", 3));
        assert_eq!(silent(&mut g), Next::Rest);
        assert!(tell(&mut g, "met", "x").is_err());
    }

    #[test]
    fn a_reply_marker_counts_when_there_is_no_tool() {
        assert_eq!(marked("All good.\n\n**NOVA GOAL c1: met | 90 passed**", "c1"), Some((Verdict::Met, "90 passed".into())));
        assert_eq!(marked("nova goal C1: not met | two tests", "c1").unwrap().0, Verdict::Left);
        assert!(marked("NOVA GOAL c1: met", "c1").is_none() && marked("I will end with NOVA GOAL c1: met | x", "c1").is_none() && marked("é NOVA", "c1").is_none());
        let mut g = begun();
        g.ready();
        assert_eq!(g.next(IDLE, &format!("Which one?\n{}", mark(&g, "needs_user | Postgres or SQLite?"))), Next::Rest);
        assert_eq!((g.state, g.why.as_str()), (State::Asks, "Postgres or SQLite?"));
        g.asked();
        g.answered();
        assert!(g.working());
        assert_eq!(head(silent(&mut g)), "Goal from Nova: round 2", "the answer's own turn needs no report");
    }

    #[test]
    fn a_turn_without_a_report_gets_one_nudge_and_then_pauses() {
        let mut g = begun();
        assert_eq!(head(silent(&mut g)), "Goal from Nova: no report yet");
        assert_eq!(silent(&mut g), Next::Rest);
        assert_eq!((g.state, g.why.as_str()), (State::Paused, "no report from the agent"));
        g.resume();
        assert_eq!(head(silent(&mut g)), "Goal from Nova: round 1");
        assert_eq!(head(silent(&mut g)), "Goal from Nova: no report yet", "a resumed goal gets its nudge again");
        end(&mut g, "not_met", "docs");
        assert_eq!(head(silent(&mut g)), "Goal from Nova: no report yet", "a report earns a new nudge");
    }

    #[test]
    fn the_same_work_left_or_too_many_rounds_pauses_and_can_go_on() {
        let mut g = begun();
        end(&mut g, "not_met", "The login page test fails.");
        end(&mut g, "not_met", "the login page test fails");
        assert_eq!(end(&mut g, "not_met", "The login-page test fails"), Next::Rest);
        assert!(g.state == State::Paused && g.why.contains("3 rounds"));
        let mut g = begun();
        for n in 1..MOST_ROUNDS {
            assert!(matches!(end(&mut g, "not_met", &format!("{n} tests fail")), Next::Send(_)), "{n}");
        }
        assert_eq!(end(&mut g, "not_met", "0 tests fail"), Next::Rest);
        assert_eq!((g.state, g.why.as_str()), (State::Paused, "25 rounds without meeting it"));
        g.resume();
        assert!(matches!(silent(&mut g), Next::Send(_)));
        assert!(matches!(end(&mut g, "not_met", "lint"), Next::Send(_)), "the count starts again");
    }

    #[test]
    fn it_waits_for_cards_subagents_tasks_and_the_users_messages() {
        let mut g = begun();
        tell(&mut g, "not_met", "docs").unwrap();
        g.ready();
        for s in [Seen { busy: true, ..IDLE }, Seen { asks: true, ..IDLE }, Seen { agents: true, ..IDLE }, Seen { shells: true, ..IDLE }, Seen { queued: true, ..IDLE }, Seen { held: true, ..IDLE }, Seen { limited: true, resets: true, failed: true, ..IDLE }] {
            assert_eq!(g.next(s, ""), Next::Wait, "{s:?}");
        }
        g.due = Instant::now().checked_sub(SHELL_WAIT);
        assert!(g.due.is_none() || matches!(g.next(Seen { shells: true, ..IDLE }, ""), Next::Send(_)), "a server left running does not hold it for ever");
        let mut g = Goal::new("tests pass");
        g.push();
        assert!(matches!(g.next(Seen { shells: true, ..IDLE }, ""), Next::Send(_)), "nor does it hold the first message");
        let mut g = begun();
        tell(&mut g, "met", "it loads in 0.4 s").unwrap();
        g.ready();
        assert_eq!((g.next(Seen { shells: true, ..IDLE }, ""), g.state), (Next::Rest, State::Met), "a server left running does not hide that it is met");
    }

    #[test]
    fn stop_errors_and_limits_pause_and_a_moved_chat_goes_on() {
        let mut g = begun();
        g.halt("you stopped it");
        assert_eq!((silent(&mut g), g.state), (Next::Rest, State::Paused));
        g.answered();
        assert_eq!(g.state, State::Paused, "a message does not start a stopped goal");
        g.moved();
        assert_eq!(g.state, State::Paused);
        let mut g = begun();
        g.ready();
        assert_eq!((g.next(Seen { failed: true, ..IDLE }, ""), g.state), (Next::Rest, State::Paused));
        let mut g = begun();
        g.ready();
        g.next(Seen { limited: true, failed: true, ..IDLE }, "");
        assert_eq!((g.state, g.why.as_str()), (State::Paused, "usage limit reached"));
        g.moved();
        assert!(g.working() && !g.limit);
    }

    #[test]
    fn an_edit_counts_from_the_next_check_and_tells_the_agent() {
        let mut g = begun();
        g.edit("all tests pass and lint is clean");
        assert!(tell(&mut g.clone(), "met", "90 passed").unwrap_err().contains("lint is clean"));
        g.ready();
        let Next::Send(said) = g.next(IDLE, &mark(&g, "met | 90 passed")) else { panic!("the old goal's report does not count") };
        assert!(said.contains("<old_goal>\nall tests pass\n</old_goal>") && said.contains("lint is clean") && of(&said).is_none());
        end(&mut g, "met", "both clean");
        g.edit("ship it");
        assert!(g.working(), "a met goal starts again with the new text");
        assert_eq!(head(silent(&mut g)), "Goal from Nova: the goal changed");
    }

    #[test]
    fn a_restored_goal_is_paused_and_keeps_its_rounds() {
        let mut g = begun();
        end(&mut g, "not_met", "docs");
        let mut back = Goal::load(&g.save()).unwrap();
        assert_eq!((back.state, back.why.as_str(), back.rounds.len(), back.text.as_str()), (State::Paused, "Nova was closed", 1, "all tests pass"));
        assert_eq!(silent(&mut back), Next::Rest);
        back.resume();
        assert_eq!(head(silent(&mut back)), "Goal from Nova: round 2");
        end(&mut g, "met", "done");
        assert_eq!(Goal::load(&g.save()).unwrap().state, State::Met);
        assert!(Goal::load(&json!({"state": "met"})).is_none());
    }

    #[test]
    fn a_report_for_a_cleared_goal_does_not_count_for_the_next_one() {
        let old = begun().code;
        let mut b = Goal::new("the docs are in French");
        let met = |code: &Option<String>| json!({"code": code, "state": "met", "detail": "90 passed"});
        let said = b.clone().report(&met(&old)).unwrap_err();
        assert!(said.contains("<goal>\nthe docs are in French\n</goal>"));
        b.ready();
        assert_eq!(head(b.clone().next(IDLE, &format!("NOVA GOAL {}: met | 90 passed", old.clone().unwrap()))), "/goal the docs are in French");
        assert!(b.report(&met(&old)).is_err() && b.report(&met(&old)).is_err(), "asking again with the old code changes nothing");
        let now = b.code.clone();
        assert!(b.report(&met(&now)).is_ok(), "the refusal tells the agent the goal and its code");
    }

    #[test]
    fn only_an_own_line_of_the_judged_turn_with_its_code_counts() {
        for quoted in ["> NOVA GOAL c1: met | x", "```\nNOVA GOAL c1: met | x\n```", "````text\n```\nNOVA GOAL c1: met | x\n````", "~~~\nNOVA GOAL c1: met | x", "    NOVA GOAL c1: met | x", "NOVA GOAL: met | x", "NOVA GOAL c2: met | x"] {
            assert!(marked(quoted, "c1").is_none(), "{quoted}");
        }
        assert!(marked("```\ncargo test\n```\nNOVA GOAL c1: met | x", "c1").is_some());
        let mut g = begun();
        let reply = mark(&g, "met | 90 passed");
        g.ready();
        assert_eq!((g.next(IDLE, &reply), g.state), (Next::Rest, State::Met));
        g.edit("all tests pass");
        g.push();
        assert_eq!(head(g.next(IDLE, &reply)), "Goal from Nova: round 2", "the same goal again needs a new turn");
        let mut g = begun();
        for _ in 0..SAME {
            let reply = mark(&g, "not_met | lint is red");
            g.ready();
            g.next(IDLE, &reply);
            if !g.working() {
                g.resume();
                g.push();
                assert!(matches!(g.next(IDLE, &reply), Next::Send(_)));
                assert_eq!((g.rounds.len(), g.same), (3, 0), "going on does not count the last reply again");
            }
        }
        assert_eq!(g.rounds.len(), 3);
    }

    #[test]
    fn it_waits_for_a_turn_the_cli_is_about_to_start_but_not_for_ever() {
        let mut g = begun();
        g.ready();
        assert_eq!(g.next(Seen { agents: true, ..IDLE }, ""), Next::Wait);
        g.expect();
        assert_eq!(g.next(IDLE, ""), Next::Wait, "the agent just ended, so the CLI starts a turn of its own");
        g.took();
        assert_eq!(g.next(Seen { busy: true, ..IDLE }, ""), Next::Wait);
        assert_eq!(head(silent(&mut g)), "Goal from Nova: no report yet", "one nudge, after that turn");
        g.expect();
        g.hold = None;
        assert_eq!(silent(&mut g), Next::Wait, "a task that ended during the turn is told at its end");
        g.hold = Some(Instant::now());
        assert_eq!(g.next(IDLE, ""), Next::Rest, "no turn came");
        let mut g = begun();
        g.expect();
        assert_eq!((end(&mut g, "met", "90 passed"), g.state), (Next::Rest, State::Met));
    }

    #[test]
    fn a_goal_outlives_the_limit_until_nova_carries_the_chat_on() {
        let mut g = begun();
        g.ready();
        let at = |now, waiting| Limit::of(Some(100), true, waiting, now);
        for now in [90, 100, 159] {
            assert_eq!(at(now, true), Some(Limit::Resets), "{now}");
            assert_eq!(g.next(Seen { failed: true, limited: true, resets: true, ..IDLE }, ""), Next::Wait);
        }
        g.asked();
        g.ready();
        assert_eq!(head(g.next(IDLE, "Done.")), "Goal from Nova: round 1", "the carry-on turn needs no report");
        assert_eq!((at(161, false), Limit::of(None, true, true, 90), Limit::of(Some(100), false, false, 161)), (Some(Limit::Stays), None, None));
    }

    #[test]
    fn a_turn_for_the_user_or_a_schedule_is_no_round() {
        let mut g = begun();
        for _ in 0..=SAME {
            g.asked();
            assert_eq!(head(end(&mut g, "not_met", "docs")), "Goal from Nova: round 1");
        }
        assert_eq!((g.rounds.len(), g.run), (0, 0));
        g.asked();
        assert_eq!((end(&mut g, "met", "90 passed"), g.state), (Next::Rest, State::Met), "but it can meet the goal");
    }

    #[test]
    fn a_late_failure_keeps_a_goal_with_rounds_paused() {
        let mut g = begun();
        end(&mut g, "not_met", "docs");
        let mut goals = HashMap::from([("a".to_string(), g)]);
        assert_eq!(unstarted(&mut goals, "a", false), None, "a round of Nova's own does not go to the message box");
        assert_eq!((goals["a"].state, goals["a"].why.as_str()), (State::Paused, "the agent could not start"));
        assert_eq!(unstarted(&mut goals, "a", true).as_deref(), Some("/goal all tests pass"));
        let g = goals.get_mut("a").unwrap();
        g.edit("all tests pass");
        g.push();
        assert_eq!(head(g.next(IDLE, "")), "/goal all tests pass", "typed again it starts again");
        assert!(unstarted(&mut goals, "b", true).is_none());
    }

    #[test]
    fn only_the_command_itself_is_a_goal_command() {
        assert_eq!((command("/goal x"), command("/goal"), command("/goal clear"), command("/goals"), command("a /goal")), (Some(" x"), Some(""), Some(" clear"), None, None));
    }

    #[test]
    fn a_goal_follows_its_chat_once() {
        let mut goals = HashMap::from([("a".to_string(), begun())]);
        assert!(follow(&mut goals, "a", "b") && !goals.contains_key("a") && goals["b"].working());
        assert!(!follow(&mut goals, "a", "c") && !follow(&mut goals, "b", "b") && goals.len() == 1);
    }

    #[test]
    fn the_second_click_of_a_double_click_is_ignored() {
        let mut g = begun();
        assert!(g.press() && !g.press());
        g.pressed = Instant::now().checked_sub(DOUBLE);
        assert!(g.press());
    }

    #[test]
    fn a_long_goal_is_whole_or_refused() {
        let most = "é".repeat(CHARS);
        assert!(!long(&format!(" {most} ")) && long(&format!("{most}é")));
        assert_eq!((Goal::new(&most).text.as_str(), of(&start(&most))), (most.as_str(), Some(most.as_str())));
    }
}
