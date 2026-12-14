use serde_json::Value;

pub const PROMPT: &str = "Write a handoff summary of this chat so a fresh chat can carry on from it. Plain text only, no tool calls. Cover: the goal, the decisions made and why, the current state, the files touched, what is left, and the next step.";
pub const CARRY_ON: &str = "Carry on from where it stopped.";

#[derive(Clone, Debug, PartialEq)]
pub struct Dest {
    pub model: String,
    pub account: Option<String>,
}

#[derive(Default)]
pub struct Handoffs {
    pub to: Option<Dest>,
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
    fn a_failed_stopped_or_empty_turn_starts_nothing() {
        for line in [json!({"type": "result", "is_error": true, "result": "partial"}), json!({"type": "result", "is_error": false, "result": "  "}), json!({"type": "result", "is_error": false})] {
            assert!(continuation("Fix bug", &line, None).is_err());
        }
        let bare = json!({"type": "result", "is_error": false});
        assert!(continuation("Fix bug", &bare, Some("Goal: ship it.")).unwrap().ends_with("\n\nGoal: ship it."), "a provider's result line has no text, so the chat's last reply is the summary");
        assert!(continuation("Fix bug", &json!({"type": "result", "is_error": true}), Some("partial")).is_err());
    }
}
