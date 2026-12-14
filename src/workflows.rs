use crate::config::Config;
use std::sync::Mutex;
use toml::{Table, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    NewChat,
    Review,
    Security,
    FixCi,
    Comments,
    Handoff,
    Scheduled,
}

pub const ACTS: [(Act, &str, &str); 7] = [
    (Act::NewChat, "new_chat", "New chat"),
    (Act::Review, "review", "Review"),
    (Act::Security, "security", "Security review"),
    (Act::FixCi, "fix_ci", "Fix CI"),
    (Act::Comments, "comments", "Address review comments"),
    (Act::Handoff, "handoff", "Handoff"),
    (Act::Scheduled, "scheduled", "Scheduled prompt"),
];

pub const KINDS: [&str; 3] = ["Nova action", "Slash command or prefix", "Keywords"];

#[derive(Clone, Debug, PartialEq)]
pub enum Trigger {
    Action(Act),
    Prefix(String),
    Keywords(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub name: String,
    pub trigger: Trigger,
    pub model: String,
    pub effort: String,
}

const REVIEW: &str = "Review the changes on this branch and the uncommitted changes in this folder: point out bugs, risky code and missing tests, most important first.";
const SECURITY: &str = "Review the pending changes in this folder for security issues, such as injection, unsafe input handling, leaked secrets and permission mistakes. Say how serious each one is and how to fix it.";

static SIGNED_OUT: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

pub fn act_name(a: Act) -> &'static str {
    ACTS.iter().find(|x| x.0 == a).map_or("", |x| x.2)
}

pub fn kind(t: &Trigger) -> usize {
    match t {
        Trigger::Action(_) => 0,
        Trigger::Prefix(_) => 1,
        Trigger::Keywords(_) => 2,
    }
}

pub fn describe(t: &Trigger) -> String {
    match t {
        Trigger::Action(a) => act_name(*a).into(),
        Trigger::Prefix(x) => format!("Starts with {}", x.trim()),
        Trigger::Keywords(x) => format!("Mentions {}", x.trim()),
    }
}

pub fn examples() -> [Rule; 4] {
    let rule = |name: &str, trigger| Rule { name: name.into(), trigger, model: String::new(), effort: String::new() };
    [rule("Coding", Trigger::Action(Act::NewChat)), rule("Review", Trigger::Action(Act::Review)), rule("Design", Trigger::Keywords("design, ui, css, layout".into())), rule("Security", Trigger::Action(Act::Security))]
}

pub fn parse(v: Option<&Value>) -> Vec<Rule> {
    let rule = |r: &Value| {
        let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let trigger = match r.get("kind")?.as_str()? {
            "action" => Trigger::Action(ACTS.iter().find(|a| a.1 == text("text"))?.0),
            "prefix" => Trigger::Prefix(text("text")),
            "keywords" => Trigger::Keywords(text("text")),
            _ => return None,
        };
        Some(Rule { name: text("name"), trigger, model: text("model"), effort: text("effort") })
    };
    v.and_then(Value::as_array).into_iter().flatten().filter_map(rule).collect()
}

pub fn render(rules: &[Rule]) -> Value {
    let row = |r: &Rule| {
        let (kind, text) = match &r.trigger {
            Trigger::Action(a) => ("action", ACTS.iter().find(|x| x.0 == *a).map_or("", |x| x.1).to_string()),
            Trigger::Prefix(t) => ("prefix", t.clone()),
            Trigger::Keywords(t) => ("keywords", t.clone()),
        };
        let mut t = Table::new();
        for (k, v) in [("name", r.name.clone()), ("kind", kind.into()), ("text", text), ("model", r.model.clone()), ("effort", r.effort.clone())] {
            t.insert(k.into(), Value::String(v));
        }
        Value::Table(t)
    };
    Value::Array(rules.iter().map(row).collect())
}

/// The providers whose sign-in check found no sign-in, from the last check Nova ran.
pub fn signed(out: Vec<&'static str>) {
    *SIGNED_OUT.lock().unwrap() = out;
}

fn starts(prompt: &str, prefix: &str) -> bool {
    let (p, x) = (prompt.trim_start(), prefix.trim());
    !x.is_empty() && p.get(..x.len()).is_some_and(|head| head.eq_ignore_ascii_case(x)) && (x.ends_with(|c: char| !c.is_alphanumeric()) || !p[x.len()..].starts_with(char::is_alphanumeric))
}

fn mentions(prompt: &str, words: &str) -> bool {
    let p = prompt.to_lowercase();
    let whole = |w: &str| p.match_indices(w).any(|(i, _)| !p[..i].chars().next_back().is_some_and(char::is_alphanumeric) && !p[i + w.len()..].chars().next().is_some_and(char::is_alphanumeric));
    words.split(|c: char| c == ',' || c.is_whitespace()).map(str::to_lowercase).filter(|w| !w.is_empty()).any(|w| whole(&w))
}

/// Why the rule cannot be used now, or None when it can.
pub fn skipped(c: &Config, r: &Rule) -> Option<String> {
    if r.model.is_empty() {
        return Some("Pick a model".into());
    }
    if let Trigger::Prefix(t) | Trigger::Keywords(t) = &r.trigger
        && t.trim().is_empty()
    {
        return Some("Type the words that pick it".into());
    }
    let p = crate::agents::acp::provider(&r.model).map(|p| p.0);
    if let Some(p) = p.filter(|p| !c.providers.iter().any(|x| x == p.id)) {
        return Some(format!("{} is off in Settings", p.name));
    }
    if !c.model_choices().iter().any(|m| m.1 == r.model) {
        return Some(format!("{} is off in Settings", crate::ui::bar::model_label(&r.model)));
    }
    if let Some(why) = crate::ui::bar::locked(&r.model) {
        return Some(why);
    }
    p.filter(|p| SIGNED_OUT.lock().unwrap().contains(&p.id)).map(|p| format!("Not signed in to {}", p.name))
}

/// The rule that picks the model for work started by `act` with `prompt`: the action's own rule, then the first
/// prefix rule, then the first keyword rule (both only for prompts someone typed), then the New chat rule for new chats.
pub fn routed<'a>(c: &'a Config, act: Act, prompt: &str) -> Option<&'a Rule> {
    let first = |hit: &dyn Fn(&Trigger) -> bool| c.workflows.iter().filter(|r| hit(&r.trigger)).find(|r| skipped(c, r).is_none());
    let typed = matches!(act, Act::NewChat | Act::Scheduled);
    let own = if act == Act::NewChat { None } else { first(&|t| *t == Trigger::Action(act)) };
    own.or_else(|| first(&|t| typed && matches!(t, Trigger::Prefix(x) if starts(prompt, x))))
        .or_else(|| first(&|t| typed && matches!(t, Trigger::Keywords(x) if mentions(prompt, x))))
        .or_else(|| first(&|t| act == Act::NewChat && *t == Trigger::Action(Act::NewChat)))
}

pub fn apply(mut c: Config, r: Option<&Rule>) -> Config {
    if let Some(r) = r {
        c.model = r.model.clone();
        if !r.effort.is_empty() {
            c.effort = r.effort.clone();
        }
    }
    c
}

pub fn chip(r: &Rule) -> String {
    format!("{}: {}", r.name, crate::ui::bar::model_label(&r.model))
}

pub fn note(r: &Rule) -> String {
    format!("The workflow rule **{}** picked {} for this chat. Change it in More > Workflows.", r.name, crate::ui::bar::model_label(&r.model))
}

/// Claude Code's review commands as plain prompts, for another provider's CLI that lacks them.
pub fn prompt_for(model: &str, text: &str) -> String {
    match (crate::agents::acp::provider(model), text) {
        (Some(_), "/review") => REVIEW.into(),
        (Some(_), "/security-review") => SECURITY.into(),
        _ => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, trigger: Trigger, model: &str) -> Rule {
        Rule { name: name.into(), trigger, model: model.into(), effort: String::new() }
    }

    fn config(rules: Vec<Rule>) -> Config {
        let mut c = Config { providers: vec!["codex".into()], workflows: rules, ..Config::default() };
        c.add_models(&["codex:gpt-6-luna".into()]);
        c
    }

    #[test]
    fn an_action_rule_beats_a_prefix_rule_which_beats_a_keyword_rule() {
        let c = config(vec![
            rule("Words", Trigger::Keywords("design, ui".into()), "claude-haiku-5-5"),
            rule("Slash", Trigger::Prefix("/design".into()), "codex:gpt-6-luna"),
            rule("Review", Trigger::Action(Act::Review), "claude-opus-5-5"),
            rule("Coding", Trigger::Action(Act::NewChat), "claude-sonnet-5-5"),
        ]);
        let named = |act, p: &str| routed(&c, act, p).map(|r| r.name.as_str());
        assert_eq!(named(Act::NewChat, "/design the UI"), Some("Slash"), "a prefix rule beats a keyword rule that comes first");
        assert_eq!(named(Act::NewChat, "fix the UI please"), Some("Words"));
        assert_eq!(named(Act::NewChat, "fix the build"), Some("Coding"), "the New chat rule takes what nothing else matched");
        assert_eq!(named(Act::Review, "/review"), Some("Review"));
        assert_eq!(named(Act::Review, "/design the UI"), Some("Review"), "the action's own rule comes before any prompt rule");
        assert_eq!(named(Act::Security, "/design the UI"), None, "Nova's own prompts are not matched by words, and New chat is for new chats");
        assert_eq!(named(Act::Scheduled, "redo the ui"), Some("Words"), "a scheduled prompt was typed, so its words count");
        assert_eq!(named(Act::Scheduled, "nothing"), None, "a schedule keeps its own model");
    }

    #[test]
    fn prefixes_and_keywords_match_whole_words_in_any_case_and_the_first_in_the_list_wins() {
        let c = config(vec![rule("A", Trigger::Keywords("CSS, layout".into()), "claude-haiku-5-5"), rule("B", Trigger::Keywords("css".into()), "claude-opus-5-5"), rule("P", Trigger::Prefix("design:".into()), "codex:gpt-6-luna"), rule("S", Trigger::Prefix("/ship".into()), "codex:gpt-6-luna")]);
        let named = |p: &str| routed(&c, Act::NewChat, p).map(|r| r.name.as_str());
        assert_eq!(named("tidy the css."), Some("A"), "the first rule in the list wins");
        assert_eq!(named("Fix the Layout"), Some("A"), "case does not matter");
        assert_eq!(named("csstidy and layouts"), None, "only whole words count");
        assert_eq!(named("  DESIGN: a logo"), Some("P"));
        assert_eq!(named("redesign: a logo"), None, "a prefix sits at the start");
        assert_eq!(named("/ship it"), Some("S"));
        assert_eq!(named("/shipping it"), None, "a slash command ends at its last letter");
        assert_eq!(routed(&config(Vec::new()), Act::NewChat, "css"), None, "with no rules nothing is picked");
    }

    #[test]
    fn a_rule_that_cannot_run_is_skipped_for_the_next_one() {
        let mut c = config(vec![rule("Empty", Trigger::Keywords("css".into()), ""), rule("Codex", Trigger::Keywords("css".into()), "codex:gpt-6-luna"), rule("Grok", Trigger::Keywords("css".into()), "grok:grok-5"), rule("Opus", Trigger::Keywords("css".into()), "claude-opus-5-5")]);
        assert_eq!(skipped(&c, &c.workflows[0]).as_deref(), Some("Pick a model"));
        assert_eq!(routed(&c, Act::NewChat, "css").map(|r| r.name.as_str()), Some("Codex"));
        c.providers.clear();
        assert_eq!(skipped(&c, &c.workflows[1]).as_deref(), Some("Codex is off in Settings"));
        c.providers.push("grok".into());
        c.add_models(&["grok:grok-5".into()]);
        signed(vec!["grok"]);
        assert_eq!(skipped(&c, &c.workflows[2]).as_deref(), Some("Not signed in to Grok"));
        signed(Vec::new());
        c.hidden_models.push("grok:grok-5".into());
        assert!(skipped(&c, &c.workflows[2]).is_some(), "a model switched off is skipped");
        assert_eq!(routed(&c, Act::NewChat, "css").map(|r| r.name.as_str()), Some("Opus"));
    }

    #[test]
    fn rules_survive_the_config_file_and_a_rule_sets_model_and_effort() {
        let rules = vec![rule("Design", Trigger::Prefix("/design".into()), "codex:gpt-6-luna"), Rule { effort: "low".into(), ..rule("Fix", Trigger::Action(Act::FixCi), "claude-haiku-5-5") }];
        assert_eq!(parse(Some(&render(&rules))), rules);
        let c = apply(Config::default(), Some(&rules[1]));
        assert_eq!((c.model.as_str(), c.effort.as_str()), ("claude-haiku-5-5", "low"));
        assert_eq!(apply(Config::default(), Some(&rules[0])).effort, Config::default().effort, "no effort keeps the bar's");
        assert_eq!(prompt_for("codex:gpt-6-luna", "/review"), REVIEW);
        assert_eq!(prompt_for("claude-opus-5-5", "/review"), "/review");
    }
}
