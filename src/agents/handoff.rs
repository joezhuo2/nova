use super::acp::{PROVIDERS, provider};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const PROMPT: &str = "Write a handoff summary of this chat so a fresh chat can carry on from it. Plain text only, no tool calls. Cover: the goal, the decisions made and why, the current state, the files touched, what is left, and the next step.";
pub const MOVED: &str = "**Moved to ";
pub const CARRY_ON: &str = "Carry on from where it stopped.";
pub const RESET: &str = "The usage limit has reset. Carry on from where you stopped.";
pub const CLOSED: &str = "Nova closed while you were working, so your subagents and background commands stopped too. Check what is already done, then carry on from where you stopped.";

pub fn reset(until: u64, now: u64) -> bool {
    until != u64::MAX && now >= until.saturating_add(60)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dest {
    pub model: String,
    pub account: Option<String>,
}

#[derive(Default)]
pub struct Handoffs {
    pub to: Option<Dest>,
    seen: HashSet<(String, u64)>,
    tried: HashMap<String, Vec<(String, u64)>>,
}

impl Handoffs {
    pub fn first(&mut self, id: &str, until: u64) -> bool {
        self.seen.insert((id.into(), until))
    }

    pub fn tried(&self, id: &str, own: Option<(&str, u64)>, now: u64) -> Vec<(String, u64)> {
        let mut tried: Vec<(String, u64)> = self.tried.get(id).into_iter().flatten().filter(|t| t.1 > now).cloned().collect();
        if let Some((key, until)) = own.filter(|o| !tried.iter().any(|t| t.0 == o.0)) {
            tried.push((key.into(), until));
        }
        tried
    }

    pub fn started(&mut self, new: &str, tried: Vec<(String, u64)>) {
        self.tried.insert(new.into(), tried);
    }
}

pub use crate::accounts::{CLAUDE, join, split};

pub fn key(model: &str, account: Option<&str>) -> String {
    if crate::local::is(model) {
        return crate::local::ID.into();
    }
    join(provider(model).map_or(CLAUDE, |p| p.0.id), account)
}

pub fn label(key: &str) -> String {
    let name = |id: &str| PROVIDERS.iter().find(|p| p.id == id).map_or_else(|| if id == CLAUDE { "Claude".into() } else { id.to_string() }, |p| p.name.into());
    match split(key) {
        (CLAUDE, None) => "Claude (subscription)".into(),
        (p, Some(a)) => format!("{} ({a})", name(p)),
        _ if key == crate::local::ID => "a local model".into(),
        (p, None) => name(p),
    }
}

pub fn login_label(key: &str) -> String {
    match split(key) {
        (p, None) if p != CLAUDE && crate::accounts::login(p).is_some() => format!("{} (main login)", label(key)),
        _ => label(key),
    }
}

pub fn ranked(order: &[String], providers: &[String], logins: &[String]) -> Vec<String> {
    let on = std::iter::once(CLAUDE).chain(PROVIDERS.iter().map(|p| p.id).filter(|p| providers.iter().any(|x| x == p)));
    let all: Vec<String> = on.flat_map(|p| std::iter::once(p.to_string()).chain(logins.iter().filter(move |l| split(l).0 == p && l.contains('/')).cloned())).collect();
    let mut out: Vec<String> = order.iter().filter(|k| all.contains(k)).cloned().collect();
    out.extend(all.into_iter().filter(|k| !order.contains(k)));
    out
}

pub fn next<'a>(ranked: &'a [String], tried: &[(String, u64)], usable: impl Fn(&str) -> bool) -> impl Iterator<Item = &'a String> {
    ranked.iter().filter(move |k| !tried.iter().any(|t| t.0 == **k) && usable(k))
}

pub fn by_itself(own: &str, key: &str, pays: impl Fn(&str) -> Option<bool>) -> bool {
    pays(key) == Some(false) || pays(own) == Some(true)
}

pub fn dest(key: &str, from: &str, models: &[&str], default: &str) -> Dest {
    let first = |pick: &dyn Fn(&str) -> bool| [from, default].into_iter().chain(models.iter().copied()).find(|m| pick(m)).map(str::to_string);
    let (p, account) = split(key);
    let account = Some(account.map_or_else(|| crate::accounts::main_name(p), Into::into));
    let model = match p {
        CLAUDE => first(&crate::local::claude).unwrap_or_else(|| default.into()),
        p => first(&|m| provider(m).is_some_and(|x| x.0.id == p)).unwrap_or_else(|| format!("{p}:")),
    };
    Dest { model, account }
}

pub fn continuation(title: &str, result: &Value, said: Option<&str>) -> Result<String, String> {
    let summary = result["result"].as_str().or(said).map(str::trim).filter(|s| !s.is_empty());
    match summary {
        Some(s) if result["is_error"] != true => Ok(format!("{EARLIER}{title}\".{SUMMARY}{s}")),
        _ => Err("The handoff summary did not finish, so no new chat was started".into()),
    }
}

const CARRIED: usize = 8;
const CARRIED_CHARS: usize = 600;
const EARLIER_CHARS: usize = 40_000;
const EARLIER: &str = "This continues an earlier chat, \"";
const MESSAGES: &str = " Its last messages follow.\n\n";
const SUMMARY: &str = " Its handoff summary follows.\n\n";
const NEW: &str = "\n\nThe new message follows.\n\n";
const TITLE: &str = "Handoff: ";

pub fn titled(title: &str) -> String {
    format!("{TITLE}{}", title.trim_start_matches(TITLE)).chars().take(60).collect()
}

pub fn stopped(key: &str, until: u64) -> String {
    format!("{} {}", login_label(key), if until == u64::MAX { "reached the spend cap" } else { "reached its usage limit" })
}

pub(super) fn handed(text: &str) -> Option<(String, &str)> {
    let (before, rest) = text.split_once(EARLIER)?;
    let (earlier, new) = match rest.split_once(MESSAGES) {
        Some((_, body)) => body.rsplit_once(NEW)?,
        None => (rest.split_once(SUMMARY)?.1, ""),
    };
    Some((if mentions(before) { earlier.into() } else { format!("User: {}\n\n{earlier}", before.trim()) }, new))
}

pub fn newest(text: &str) -> Option<String> {
    text.starts_with(EARLIER).then(|| text.rsplit_once(NEW).map(|t| t.1.to_string())).flatten()
}

fn mentions(text: &str) -> bool {
    let mut rest = text.trim_start();
    while let Some(name) = rest.strip_prefix('@') {
        let end = match name.strip_prefix('"') {
            Some(quoted) => quoted.find('"').map_or(name.len(), |k| k + 2),
            None => name.find(char::is_whitespace).unwrap_or(name.len()),
        };
        rest = name[end..].trim_start();
    }
    rest.is_empty()
}

pub fn carried(title: &str, provider: &str, why: &str, said: &[(bool, &str)], text: &str) -> String {
    let (mut earlier, mut said) = (String::new(), said.to_vec());
    if let Some(first) = said.iter_mut().find(|m| m.0)
        && let Some((before, new)) = handed(first.1)
    {
        (earlier, first.1) = (before, new);
    }
    said.retain(|(user, t)| !t.trim().is_empty() && !(*user && [CARRY_ON, RESET, CLOSED, PROMPT].iter().any(|own| t.trim() == *own)));
    let (from, asked) = (said.len().saturating_sub(CARRIED), said.iter().rposition(|m| m.0));
    let cut = |t: &str, most: usize| if t.chars().count() > most { t.chars().take(most).chain(['…']).collect() } else { t.to_string() };
    let line = |(k, (user, t)): (usize, &(bool, &str))| format!("{}: {}", if *user { "User" } else { provider }, cut(t.trim(), if asked == Some(k) { usize::MAX } else { CARRIED_CHARS }));
    let over = earlier.chars().count().saturating_sub(EARLIER_CHARS);
    let before = if over > 0 && asked.is_some() { ['…'].into_iter().chain(earlier.chars().skip(over)).collect() } else { earlier };
    let lines = said.iter().enumerate().filter(|(k, _)| *k >= from || asked == Some(*k)).map(line);
    let lines: Vec<String> = Some(before).filter(|b| !b.is_empty()).into_iter().chain(lines).collect();
    format!("{EARLIER}{title}\", that {why}.{MESSAGES}{}{NEW}{text}", lines.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_finished_summary_becomes_the_first_message_of_the_new_chat() {
        let line = json!({"type": "result", "subtype": "success", "is_error": false, "result": "  Goal: ship it.\nNext: test.  "});
        assert_eq!(continuation("Fix bug", &line, Some("other")).unwrap(), "This continues an earlier chat, \"Fix bug\". Its handoff summary follows.\n\nGoal: ship it.\nNext: test.");
    }

    #[test]
    fn a_chat_that_cannot_resume_hands_on_its_last_messages_and_the_new_one() {
        let long = "x".repeat(700);
        let mut said = vec![(true, "old"); 9];
        said.extend([(false, long.as_str()), (true, " Fix the bar "), (false, "Done.")]);
        let text = carried("Bar", "Gemini", "Gemini could not resume", &said, "Now the tests");
        assert!(text.starts_with("This continues an earlier chat, \"Bar\", that Gemini could not resume."));
        assert!(text.ends_with("User: Fix the bar\n\nGemini: Done.\n\nThe new message follows.\n\nNow the tests"));
        assert_eq!(text.matches("User: old").count(), 5);
        assert!(text.contains(&format!("Gemini: {}…", "x".repeat(600))));
    }

    #[test]
    fn the_unanswered_request_goes_along_whole_and_a_second_move_nests_nothing() {
        let request = format!("Fix the bar. {}", "All of this matters. ".repeat(200));
        let mut said = vec![(true, "Hello"), (false, "Hi."), (true, request.as_str())];
        said.extend([(false, "Working on it.")].repeat(9));
        said.push((true, RESET));
        let why = |key: &str, until: u64| format!("stopped because {}", stopped(key, until));
        let first = carried("Bar", "Codex", &why("codex", 900), &said, CARRY_ON);
        assert!(first.starts_with("This continues an earlier chat, \"Bar\", that stopped because Codex (main login) reached its usage limit."), "{first}");
        assert!(!first.contains("could not resume") && first.contains(&format!("User: {}\n\nCodex: Working", request.trim())), "the request is older than the last 8 messages and still whole");
        let pinned = format!("@notes.md {first}");
        let second = carried(&titled("Bar"), "Codex", &why("codex/Work", u64::MAX), &[(true, pinned.as_str()), (false, "Half done.")], CARRY_ON);
        assert_eq!((second.matches(EARLIER).count(), second.matches(NEW).count(), second.matches(CARRY_ON).count(), second.matches(request.trim()).count()), (1, 1, 1, 1), "{second}");
        assert!(second.contains("that stopped because Codex (Work) reached the spend cap.") && second.contains("Codex: Half done."));
        let third = carried("Bar", "Claude", "Claude could not resume", &[(true, second.as_str()), (false, "Done."), (true, request.as_str())], CARRY_ON);
        assert!(third.matches(EARLIER).count() == 1 && third.contains(&format!("Claude: Done.\n\nUser: {}{NEW}", request.trim())));
        let summary = continuation("Bar", &json!({"result": "Goal: ship it."}), None).unwrap();
        let after = carried("Bar", "Codex", "Codex could not resume", &[(true, summary.as_str())], CARRY_ON);
        assert!(after.matches(EARLIER).count() == 1 && after.contains("Goal: ship it."));
        assert_eq!(titled("Handoff: Bar"), "Handoff: Bar");
    }

    #[test]
    fn moving_on_drops_none_of_the_users_own_words() {
        let near = format!("{CARRY_ON} Then rename foo to bar");
        let text = carried("Bar", "Codex", "x", &[(true, "Hello"), (false, "Hi."), (true, near.as_str())], CARRY_ON);
        assert!(text.contains(&format!("User: {near}")), "{text}");
        let request = format!("Fix the bar. {}The end.", "All of this matters. ".repeat(500));
        let first = carried("Bar", "Codex", "x", &[(true, request.as_str()), (false, "Shall I?")], "yes");
        let second = carried("Bar", "Codex", "x", &[(true, first.as_str()), (false, "Working.")], CARRY_ON);
        assert!(second.contains(&request) && second.contains("Shall I?") && second.contains("User: yes"), "a short reply cuts nothing before it");
        let pasted = format!("What does this mean? {first}");
        let late = carried("Bar", "Codex", "x", &[(true, "Hello"), (false, "Hi."), (true, pasted.as_str())], CARRY_ON);
        assert!(late.contains("User: Hello") && late.contains("User: What does this mean?"), "a pasted hand-off is the user's own text");
        let early = carried("Bar", "Codex", "x", &[(true, pasted.as_str())], CARRY_ON);
        assert!(early.contains("User: What does this mean?\n\nUser: Fix the bar."));
        assert!(mentions("@notes.md @\"receipts/march list.txt\" ") && !mentions("@notes.md look: ") && mentions(""));
    }

    #[test]
    fn the_ranking_keeps_the_users_order_and_the_choice_skips_off_signed_out_and_limited_entries() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let ranked = ranked(&s(&["gemini", "codex", "claude/Key", "claude"]), &s(&["kiro", "codex"]), &s(&["claude", "claude/Key", "gemini/Old"]));
        assert_eq!(ranked, ["codex", "claude/Key", "claude", "kiro"], "a provider that is off drops out; one not ranked yet goes last");
        assert_eq!(ranked.iter().map(|k| label(k)).collect::<Vec<_>>(), ["Codex", "Claude (Key)", "Claude (subscription)", "Kiro"]);
        let usable = |k: &str| k != "codex" && k != "claude/Key";
        let t = |v: &[&str]| v.iter().map(|x| (x.to_string(), 9)).collect::<Vec<_>>();
        assert_eq!(next(&ranked, &t(&["claude"]), usable).next().map(String::as_str), Some("kiro"), "signed out, limited and the chat's own entry are skipped");
        assert_eq!(next(&ranked, &t(&["claude", "kiro"]), usable).next(), None);
    }

    #[test]
    fn one_limit_switches_once_and_never_back_to_a_provider_that_ran_out() {
        let mut h = Handoffs::default();
        assert!(h.first("a", 99) && !h.first("a", 99), "one switch per limit event");
        assert!(h.first("a", 500), "a later limit is a new event");
        let tried = h.tried("a", Some(("claude", 900)), 100);
        h.started("b", tried);
        let both = h.tried("b", Some(("codex", 700)), 100);
        assert_eq!(both, [("claude".to_string(), 900), ("codex".to_string(), 700)], "the chat that took over knows both ran out");
        let ranked = ["claude".to_string(), "codex".to_string()];
        assert_eq!(next(&ranked, &both, |_| true).next(), None, "so it never switches back");
        assert_eq!(next(&ranked, &h.tried("b", Some(("codex", 2000)), 901), |_| true).next().map(String::as_str), Some("claude"), "until that limit has reset");
    }

    #[test]
    fn the_next_login_is_never_a_pay_per_use_one_by_itself() {
        let logins = ["claude/Home", "claude/Key", "codex/Work", "codex/Spare"].map(String::from);
        let ranked = ranked(&[], &["codex".to_string()], &logins);
        assert_eq!(ranked, ["claude", "claude/Home", "claude/Key", "codex", "codex/Work", "codex/Spare"]);
        let pays = |k: &str| (k != "claude/Gone").then_some(k == "claude/Key" || k == "codex/Work");
        let pick = |own: &str, tried: &[&str]| {
            let tried: Vec<_> = tried.iter().map(|k| (k.to_string(), 9)).collect();
            next(&ranked, &tried, |k| split(k).0 == split(own).0 && by_itself(own, k, pays)).next().cloned()
        };
        assert_eq!(pick("codex", &["codex"]).as_deref(), Some("codex/Spare"), "the API key login is passed over");
        assert_eq!(pick("codex/Spare", &["codex", "codex/Spare"]), None, "every subscription is used up, so it stops");
        assert_eq!(pick("claude", &["claude", "claude/Home"]), None);
        assert_eq!(pick("claude/Gone", &["claude", "claude/Home"]), None, "a login nothing is known of never leads to a paid one");
        assert!(!by_itself("claude", "claude/Gone", pays) && by_itself("claude/Key", "claude/Gone", pays));
        assert_eq!(pick("codex/Work", &["codex/Work", "codex"]).as_deref(), Some("codex/Spare"));
        assert_eq!((login_label("codex").as_str(), login_label("codex/Work").as_str(), login_label("claude").as_str()), ("Codex (main login)", "Codex (Work)", "Claude (subscription)"));
    }

    #[test]
    fn the_destination_keeps_the_model_family_on_another_account_or_takes_the_providers_first_model() {
        let models = ["claude-opus-5-5", "codex:gpt-6", "codex:gpt-6-luna", "kiro:auto"];
        assert_eq!(dest("claude/Key", "claude-sonnet-5-5", &models, "claude-fable-5-2"), Dest { model: "claude-sonnet-5-5".into(), account: Some("Key".into()) });
        assert_eq!(dest("claude", "codex:gpt-6", &models, "claude-fable-5-2"), Dest { model: "claude-fable-5-2".into(), account: Some(crate::accounts::DEFAULT.into()) });
        assert_eq!(dest("codex", "claude-opus-5-5", &models, "claude-fable-5-2").model, "codex:gpt-6");
        assert_eq!(dest("qwen", "claude-opus-5-5", &models, "claude-fable-5-2").model, "qwen:", "a provider with no listed model starts on its own default");
        assert_eq!(key("claude-opus-5-5", Some("Key")), "claude/Key");
        assert_eq!(key("claude-opus-5-5", Some(crate::accounts::DEFAULT)), "claude");
        assert_eq!((key("codex:gpt-6", Some("Work")), key("codex:gpt-6", None)), ("codex/Work".into(), "codex".into()));
        assert_eq!(dest("codex/Work", "codex:gpt-6", &models, "claude-fable-5-2"), Dest { model: "codex:gpt-6".into(), account: Some("Work".into()) }, "another login keeps the model");
    }

    #[test]
    fn a_chat_carries_on_a_minute_after_its_limit_resets() {
        assert!(!reset(1000, 1000) && !reset(1000, 1059) && reset(1000, 1060));
        assert!(!reset(u64::MAX, u64::MAX), "the spend cap never resets");
    }

    #[test]
    fn a_failed_stopped_or_empty_turn_starts_nothing() {
        for line in [json!({"type": "result", "is_error": true, "result": "partial"}), json!({"type": "result", "is_error": false, "result": "  "}), json!({"type": "result", "is_error": false})] {
            assert!(continuation("Fix bug", &line, None).is_err());
        }
        let bare = json!({"type": "result", "is_error": false});
        assert!(continuation("Fix bug", &bare, Some("Goal: ship it.")).unwrap().ends_with("\n\nGoal: ship it."), "a provider's result line has no text, so the chat's last reply is the summary");
        assert!(continuation("Fix bug", &json!({"type": "result", "is_error": true}), Some("partial")).is_err());
    }
}
