use super::acp::{PROVIDERS, provider};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const PROMPT: &str = "Write a handoff summary of this chat so a fresh chat can carry on from it. Plain text only, no tool calls. Cover: the goal, the decisions made and why, the current state, the files touched, what is left, and the next step.";
pub const CARRY_ON: &str = "Carry on from where it stopped.";
pub const RESET: &str = "The usage limit has reset. Carry on from where you stopped.";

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
    tried: HashMap<String, Vec<String>>,
    keys: HashMap<String, String>,
}

impl Handoffs {
    pub fn first(&mut self, id: &str, until: u64) -> bool {
        self.seen.insert((id.into(), until))
    }

    pub fn key_of(&self, id: &str) -> Option<&String> {
        self.keys.get(id)
    }

    pub fn tried(&self, id: &str, own: Option<&str>) -> Vec<String> {
        let mut tried = self.tried.get(id).cloned().unwrap_or_default();
        if let Some(own) = own.filter(|o| !tried.iter().any(|k| k == o)) {
            tried.push(own.into());
        }
        tried
    }

    pub fn started(&mut self, new: &str, key: String, tried: Vec<String>) {
        self.keys.insert(new.into(), key);
        self.tried.insert(new.into(), tried);
    }
}

pub const CLAUDE: &str = "claude";

pub fn key(model: &str, account: Option<&str>) -> String {
    if crate::local::is(model) {
        return crate::local::ID.into();
    }
    match (provider(model), account.filter(|a| *a != crate::accounts::DEFAULT)) {
        (Some((p, _)), _) => p.id.into(),
        (None, Some(a)) => format!("{CLAUDE}/{a}"),
        (None, None) => CLAUDE.into(),
    }
}

pub fn account(key: &str) -> Option<&str> {
    match key.strip_prefix(CLAUDE) {
        Some("") => Some(crate::accounts::DEFAULT),
        Some(rest) => rest.strip_prefix('/'),
        None => None,
    }
}

pub fn label(key: &str) -> String {
    match account(key) {
        Some(crate::accounts::DEFAULT) => "Claude (subscription)".into(),
        Some(a) => format!("Claude ({a})"),
        None if key == crate::local::ID => "a local model".into(),
        None => PROVIDERS.iter().find(|p| p.id == key).map_or(key.into(), |p| p.name.into()),
    }
}

pub fn ranked(order: &[String], providers: &[String], accounts: &[String]) -> Vec<String> {
    let claude = std::iter::once(CLAUDE.to_string()).chain(accounts.iter().filter(|a| *a != crate::accounts::DEFAULT).map(|a| format!("{CLAUDE}/{a}")));
    let all: Vec<String> = claude.chain(PROVIDERS.iter().filter(|p| providers.iter().any(|x| x == p.id)).map(|p| p.id.to_string())).collect();
    let mut out: Vec<String> = order.iter().filter(|k| all.contains(k)).cloned().collect();
    out.extend(all.into_iter().filter(|k| !order.contains(k)));
    out
}

pub fn next<'a>(ranked: &'a [String], tried: &[String], usable: impl Fn(&str) -> bool) -> impl Iterator<Item = &'a String> {
    ranked.iter().filter(move |k| !tried.contains(k) && usable(k))
}

pub fn dest(key: &str, from: &str, models: &[&str], default: &str) -> Dest {
    let first = |pick: &dyn Fn(&str) -> bool| [from, default].into_iter().chain(models.iter().copied()).find(|m| pick(m)).map(str::to_string);
    match account(key) {
        Some(a) => Dest { model: first(&crate::local::claude).unwrap_or_else(|| default.into()), account: Some(a.into()) },
        None => Dest { model: first(&|m| provider(m).is_some_and(|p| p.0.id == key)).unwrap_or_else(|| format!("{key}:")), account: None },
    }
}

pub fn continuation(title: &str, result: &Value, said: Option<&str>) -> Result<String, String> {
    let summary = result["result"].as_str().or(said).map(str::trim).filter(|s| !s.is_empty());
    match summary {
        Some(s) if result["is_error"] != true => Ok(format!("This continues an earlier chat, \"{title}\". Its handoff summary follows.\n\n{s}")),
        _ => Err("The handoff summary did not finish, so no new chat was started".into()),
    }
}

const CARRIED: usize = 8;
const CARRIED_CHARS: usize = 600;

pub fn carried(title: &str, provider: &str, said: &[(bool, &str)], text: &str) -> String {
    let line = |(user, t): &(bool, &str)| {
        let t = t.trim();
        let short: String = t.chars().take(CARRIED_CHARS).collect();
        let more = if short.len() < t.len() { "…" } else { "" };
        format!("{}: {short}{more}", if *user { "User" } else { provider })
    };
    let lines: Vec<String> = said[said.len().saturating_sub(CARRIED)..].iter().map(line).collect();
    format!("This continues an earlier chat, \"{title}\", that {provider} could not resume. Its last messages follow.\n\n{}\n\nThe new message follows.\n\n{text}", lines.join("\n\n"))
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
        let text = carried("Bar", "Gemini", &said, "Now the tests");
        assert!(text.starts_with("This continues an earlier chat, \"Bar\", that Gemini could not resume."));
        assert!(text.ends_with("User: Fix the bar\n\nGemini: Done.\n\nThe new message follows.\n\nNow the tests"));
        assert_eq!(text.matches("User: old").count(), 5);
        assert!(text.contains(&format!("Gemini: {}…", "x".repeat(600))));
    }

    #[test]
    fn the_ranking_keeps_the_users_order_and_the_choice_skips_off_signed_out_and_limited_entries() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let ranked = ranked(&s(&["gemini", "codex", "claude/Key", "claude"]), &s(&["kiro", "codex"]), &s(&["Claude subscription", "Key"]));
        assert_eq!(ranked, ["codex", "claude/Key", "claude", "kiro"], "a provider that is off drops out; one not ranked yet goes last");
        assert_eq!(ranked.iter().map(|k| label(k)).collect::<Vec<_>>(), ["Codex", "Claude (Key)", "Claude (subscription)", "Kiro"]);
        let usable = |k: &str| k != "codex" && k != "claude/Key";
        assert_eq!(next(&ranked, &s(&["claude"]), usable).next().map(String::as_str), Some("kiro"), "signed out, limited and the chat's own entry are skipped");
        assert_eq!(next(&ranked, &s(&["claude", "kiro"]), usable).next(), None);
    }

    #[test]
    fn one_limit_switches_once_and_never_back_to_a_provider_that_ran_out() {
        let mut h = Handoffs::default();
        assert!(h.first("a", 99) && !h.first("a", 99), "one switch per limit event");
        assert!(h.first("a", 500), "a later limit is a new event");
        let tried = h.tried("a", Some("claude"));
        h.started("b", "codex".into(), tried);
        assert_eq!(h.key_of("b").map(String::as_str), Some("codex"));
        assert_eq!(h.tried("b", Some("codex")), ["claude", "codex"], "the chat that took over knows both ran out");
        let ranked = ["claude".to_string(), "codex".to_string()];
        assert_eq!(next(&ranked, &h.tried("b", Some("codex")), |_| true).next(), None, "so it never switches back");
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
        assert_eq!(key("codex:gpt-6", Some("Key")), "codex");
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
