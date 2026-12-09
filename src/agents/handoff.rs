use serde_json::Value;

pub const PROMPT: &str = "Write a handoff summary of this chat so a fresh chat can carry on from it. Plain text only, no tool calls. Cover: the goal, the decisions made and why, the current state, the files touched, what is left, and the next step.";

pub fn continuation(title: &str, result: &Value, said: Option<&str>) -> Result<String, String> {
    let summary = result["result"].as_str().or(said).map(str::trim).filter(|s| !s.is_empty());
    match summary {
        Some(s) if result["is_error"] != true => Ok(format!("This continues an earlier chat, \"{title}\". Its handoff summary follows.\n\n{s}")),
        _ => Err("The handoff summary did not finish, so no new chat was started".into()),
    }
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
    fn a_failed_stopped_or_empty_turn_starts_nothing() {
        for line in [json!({"type": "result", "is_error": true, "result": "partial"}), json!({"type": "result", "is_error": false, "result": "  "}), json!({"type": "result", "is_error": false})] {
            assert!(continuation("Fix bug", &line, None).is_err());
        }
        let bare = json!({"type": "result", "is_error": false});
        assert!(continuation("Fix bug", &bare, Some("Goal: ship it.")).unwrap().ends_with("\n\nGoal: ship it."), "a provider's result line has no text, so the chat's last reply is the summary");
        assert!(continuation("Fix bug", &json!({"type": "result", "is_error": true}), Some("partial")).is_err());
    }
}
