use crate::agents::{Agent, Source};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    /// Seconds between runs.
    Every(u64),
    /// Minutes after local midnight.
    Daily(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub when: When,
    pub prompt: String,
    pub folder: Option<PathBuf>,
    pub model: String,
    pub effort: String,
    pub mode: String,
    /// Unix seconds of the next run.
    pub next: u64,
    pub chat: Option<String>,
    pub title: String,
    pub failed: Option<String>,
    pub waiting: Option<u64>,
}

pub const FIND_SECS: u64 = 30;
pub const NOT_FOUND: &str = "The chat was not found";
pub const HELD: &str = "Another program has the chat open";

#[derive(Debug, PartialEq)]
pub enum Step {
    Wait,
    Queue,
    Send,
    Fail(String),
}

impl Schedule {
    pub fn bound(&self) -> Option<&str> {
        self.chat.as_deref().filter(|c| !c.is_empty())
    }

    pub fn aim(&mut self, chat: Option<(String, String)>) {
        let (chat, title) = chat.unzip();
        (self.chat, self.title, self.failed, self.waiting) = (chat, title.unwrap_or_default(), None, None);
    }
}

pub fn target(args: &str) -> (Option<bool>, &str) {
    match args.trim().split_once(char::is_whitespace) {
        Some(("here", rest)) => (Some(true), rest),
        Some(("new", rest)) => (Some(false), rest),
        _ => (None, args),
    }
}

pub fn step(a: Option<&Agent>, live: bool, hold: bool, stuck: Option<String>, waited: u64, now: u64) -> Step {
    let late = |why: &str| if waited < FIND_SECS { Step::Wait } else { Step::Fail(why.into()) };
    let Some(a) = a else { return late(NOT_FOUND) };
    if hold || a.limited_until.is_some_and(|u| u > now) {
        return Step::Wait;
    }
    match stuck {
        _ if live && a.busy() => Step::Queue,
        _ if live => Step::Send,
        Some(why) => Step::Fail(why),
        None if a.source == Source::External && a.ended.is_none() => late(HELD),
        None => Step::Send,
    }
}

impl When {
    pub fn label(self) -> String {
        match self {
            When::Every(s) if s % 3600 == 0 => format!("every {}h", s / 3600),
            When::Every(s) => format!("every {}m", s / 60),
            When::Daily(m) => format!("daily {:02}:{:02}", m / 60, m % 60),
        }
    }

    /// The first run later than `now`, keeping the rhythm that led to `from`; `offset` is local time minus UTC in seconds.
    pub fn after(self, from: u64, now: u64, offset: i64) -> u64 {
        match self {
            When::Every(s) => from + (now.saturating_sub(from) / s + 1) * s,
            When::Daily(m) => {
                let local = now as i64 + offset;
                let at = local - local.rem_euclid(86_400) + i64::from(m) * 60;
                (if at > local { at } else { at + 86_400 } - offset) as u64
            }
        }
    }
}

/// `/schedule` arguments: "every 30m PROMPT", "2h PROMPT" or "daily 09:00 PROMPT".
pub fn parse(args: &str) -> Option<(When, &str)> {
    let args = args.trim();
    let (kind, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
    let (daily, rest) = match kind {
        "every" | "daily" => (kind == "daily", rest.trim_start()),
        _ => (false, args),
    };
    let (spec, prompt) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let when = if daily {
        let (h, m) = spec.split_once(':')?;
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(When::Daily(h * 60 + m))?
    } else {
        let unit = match spec.chars().last()? {
            'm' => 60,
            'h' => 3600,
            _ => return None,
        };
        let n: u64 = spec[..spec.len() - 1].parse().ok()?;
        (1..=10_000).contains(&n).then_some(When::Every(n * unit))?
    };
    Some((when, prompt.trim()))
}

/// The schedules due at `now`, each moved on to its next run.
pub fn due(list: &mut [Schedule], now: u64, offset: i64) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, s) in list.iter_mut().enumerate().filter(|(_, s)| s.next <= now) {
        out.push(i);
        s.next = s.when.after(s.next, now, offset);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_arguments_parse_and_round_trip() {
        assert_eq!(parse("every 30m run the tests"), Some((When::Every(1800), "run the tests")));
        assert_eq!(parse("2h  check CI\nand fix it"), Some((When::Every(7200), "check CI\nand fix it")));
        assert_eq!(parse("daily 09:05 standup notes"), Some((When::Daily(545), "standup notes")));
        assert_eq!(parse("daily 9:00"), Some((When::Daily(540), "")));
        for bad in ["", "every", "every 0m x", "every 5s x", "daily 24:00 x", "daily nine x", "dialy 09:00 x", "every m x", "30 x"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        for when in [When::Every(1800), When::Every(5400), When::Every(7200), When::Daily(0), When::Daily(1439)] {
            assert_eq!(parse(&when.label()), Some((when, "")), "{}", when.label());
        }
    }

    #[test]
    fn the_word_before_the_time_picks_the_chat() {
        assert_eq!(target("here every 30m go"), (Some(true), "every 30m go"));
        assert_eq!(target("new daily 09:00 go"), (Some(false), "daily 09:00 go"));
        assert_eq!(target("30m new branch"), (None, "30m new branch"), "the same word in the prompt stays there");
    }

    #[test]
    fn a_run_waits_queues_resumes_or_fails_by_the_state_of_its_chat() {
        use crate::agents::{AgentEvent, Status, Store};
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
        let mut a = store.get("a").unwrap().clone();
        let fail = |why: &str| Step::Fail(why.into());
        assert_eq!(step(None, false, false, None, 5, 100), Step::Wait, "its transcript may still be loading");
        assert_eq!(step(None, false, false, None, FIND_SECS, 100), fail(NOT_FOUND));
        a.status = Status::Waiting;
        assert_eq!(step(Some(&a), true, false, None, 0, 100), Step::Send);
        assert_eq!(step(Some(&a), false, false, None, 0, 100), Step::Send, "an ended chat is resumed");
        assert_eq!(step(Some(&a), true, true, None, 0, 100), Step::Wait, "a restarting chat is not sent to");
        assert_eq!(step(Some(&a), false, false, Some("no".into()), 0, 100), fail("no"));
        for busy in [Status::Working, Status::NeedsPermission] {
            a.status = busy;
            assert_eq!(step(Some(&a), true, false, None, 0, 100), Step::Queue);
        }
        (a.status, a.limited_until) = (Status::Waiting, Some(101));
        assert_eq!(step(Some(&a), true, false, None, 999, 100), Step::Wait, "a usage limit is waited out");
        assert_eq!(step(Some(&a), true, false, None, 999, 101), Step::Send);
        (a.source, a.ended) = (Source::External, None);
        assert_eq!(step(Some(&a), false, false, None, 0, 200), Step::Wait);
        assert_eq!(step(Some(&a), false, false, None, FIND_SECS, 200), fail(HELD));
        a.ended = Some(std::time::SystemTime::now());
        assert_eq!(step(Some(&a), false, false, None, 0, 200), Step::Send);
    }

    #[test]
    fn due_schedules_fire_once_and_move_past_now() {
        let at = |when, next| Schedule { when, prompt: "go".into(), folder: None, model: "m".into(), effort: "high".into(), mode: "auto".into(), next, chat: None, title: String::new(), failed: None, waiting: None };
        // 1970-01-02 08:00 UTC, in a zone two hours ahead of UTC: 10:00 local
        let now = 86_400 + 8 * 3600;
        let mut list = vec![at(When::Every(600), 1000), at(When::Every(600), now + 100), at(When::Daily(9 * 60), 0)];
        let fired = due(&mut list, now, 7200);
        assert_eq!(fired, [0, 2], "the one not yet due stays put");
        assert_eq!(list[0].next, 1000 + 600 * 191, "many missed runs fire once and keep the rhythm");
        assert!(list[0].next > now && list[0].next <= now + 600);
        assert_eq!(list[1].next, now + 100);
        assert_eq!(list[2].next, 2 * 86_400 + 7 * 3600, "09:00 local has passed today, so tomorrow at 07:00 UTC");
        assert!(due(&mut list, now, 7200).is_empty());
        assert_eq!(When::Daily(11 * 60).after(0, now, 7200), 86_400 + 9 * 3600, "later today");
        assert_eq!(When::Every(600).after(now, now, 0), now + 600);
    }
}
