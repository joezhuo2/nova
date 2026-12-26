use crate::standards;

pub struct Role {
    pub id: &'static str,
    pub name: &'static str,
    pub tip: &'static str,
    text: &'static str,
    rules: &'static [usize],
}

const OPEN: &str = "<specialization>";
const CLOSE: &str = "</specialization>";
const HEAD: &str = "The user gave this chat a specialization in Nova. Keep to it in every reply until they change it. It wins over a work mode such as Eco where the two differ, but never over what the user asks for in a message.";

pub const ROLES: [Role; 7] = [
    Role {
        id: "ui",
        name: "UI review",
        tip: "Holds what it builds to the spacing and state rules. Asked to check, it goes through every view, state and window size and reports what is off, with numbers.",
        text: "- When you build or change an interface, hold to the rules below.
- When the user asks you to check or review, change nothing. Run the app, go through every view, state, theme and window size, and look at each in a screenshot. Report every problem, worst first: where it is, what you measured, and what it should be.
- Never call something good from the code alone. If you could not run the app or did not see a view, say so.",
        rules: &[0, 1],
    },
    Role {
        id: "bugs",
        name: "Bug hunt",
        tip: "Uses the running app like an impatient user and tries to break it. Reports each bug with the steps that show it, and fixes nothing unless you ask.",
        text: "- Run the app and try to break it like an impatient user: restart it mid-task, switch views quickly, close and reopen, double-click, enter odd and very long input, load very long lists, fill the storage, cut the connection.
- Read the code where saving, timing, background work and errors meet, and try what looks weak in the running app.
- Report each bug, worst first, with the steps that show it, what happened and what should have happened. Repeat each one before you report it, and mark what you could not repeat as a suspicion.
- Use test data and a test profile, never the user's own data. Change nothing unless the user asks for a fix.
- The app should hold to the rules below, so a break of one is a bug.",
        rules: &[2],
    },
    Role {
        id: "performance",
        name: "Performance",
        tip: "Measures first, then removes the biggest cost, one after the other, with the look and feel unchanged.",
        text: "- Measure before you change anything: start time, idle CPU, memory, and the slowest things a user does, with a lot of data loaded. Use a profiler if there is one.
- Work on the biggest cost first. Aim well past good enough, and stop when the next gain is too small to matter.
- Keep the look, motion and behaviour the same, and check that they are.
- Report every number before and after, measured the same way. If the user only asks for a review, report the costs and change nothing.",
        rules: &[3],
    },
    Role {
        id: "review",
        name: "Review",
        tip: "Looks for bugs, risky code and missing tests in the changes, most important first.",
        text: "- Look for bugs, risky code and missing tests in the changes the user names, or else in this branch and the uncommitted changes. Use your own review command or skill if you have one.
- Check each finding against the real code before you report it. Say where it is, how it fails and how to fix it, most important first, and leave out matters of style.
- Change nothing unless the user asks for a fix.",
        rules: &[],
    },
    Role {
        id: "security",
        name: "Security review",
        tip: "Looks for security problems in the changes and says how serious each one is.",
        text: "- Look for security problems in the changes the user names, or else in this branch and the uncommitted changes: injection, unsafe input handling, leaked secrets, missing permission checks, unsafe files and commands. Use your own security review command or skill if you have one.
- Check that each one can really be reached. Say how serious it is, how it could be used and how to fix it, most serious first.
- Change nothing unless the user asks for a fix.",
        rules: &[],
    },
    Role {
        id: "ideas",
        name: "Ideas only",
        tip: "Reads the code, then lists options with a recommendation in the chat. Changes nothing.",
        text: "- Read the code and notes that matter first, so every idea fits what is there.
- List the options in the chat with what each one gives and costs, say which one you would pick and why, and name the ones that are not worth doing.
- Change no files, and run nothing that changes anything, until the user asks for the work.",
        rules: &[],
    },
    Role {
        id: "ship",
        name: "Ship",
        tip: "Finishes the work, tests it, updates the changelog and follows the project's release steps. Releases only when you ask.",
        text: "- Finish what is open, run the project's own checks, and look at the change in the running app.
- Update the changelog and the docs the project keeps, then follow the project's own release steps.
- Commit, push, publish or release only what the user's message asks for. Before that, say what is ready and what is not.",
        rules: &[],
    },
];

pub fn role(id: &str) -> Option<&'static Role> {
    ROLES.iter().find(|r| r.id == id)
}

pub fn handed(asked: &str) -> Result<&'static str, String> {
    let known = ROLES.iter().map(|r| r.id).filter(|id| *id != "ship").chain([""]).find(|id| asked.eq_ignore_ascii_case(if id.is_empty() { "none" } else { id }));
    known.ok_or_else(|| format!("{asked} is not a specialization: use ui, bugs, performance, review, security, ideas or none"))
}

pub fn note(now: &str, was: &str, text: &str, rules: impl Fn(usize) -> String) -> Option<String> {
    if now == was || text.starts_with('/') || (crate::agents::relay::shown(text).is_some() && !crate::goal::is(text)) {
        return None;
    }
    let said = match (role(now), role(was)) {
        (None, None) => return None,
        (None, Some(old)) => format!("The user ended the {} specialization: from this message on, work as you normally would.", old.name),
        (Some(r), old) => {
            let over = old.map_or(String::new(), |o| format!(" The {} specialization is over.", o.name));
            let rules: Vec<String> = r.rules.iter().map(|&k| rules(k)).collect();
            [format!("# Specialization: {}\n{HEAD}{over}\n{}", r.name, r.text)].into_iter().chain(rules).collect::<Vec<_>>().join("\n\n")
        }
    };
    Some(format!("\n\n{OPEN}\n{}\n{CLOSE}", said.replace("\r\n", "\n")))
}

pub fn typed(text: &str) -> &str {
    let text = crate::lessons::typed(text);
    let cut = text.rfind(OPEN).filter(|_| text.trim_end().ends_with(CLOSE));
    cut.map_or(text, |at| text[..at].trim_end())
}

pub fn rules(k: usize, targets: [f64; 2]) -> String {
    standards::part(k, targets, true, standards::edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_told_once_replaced_ended_and_never_shown() {
        let rule = |k: usize| format!("rules {k}");
        let first = note("bugs", "", "look around", rule).unwrap();
        assert!(first.contains("# Specialization: Bug hunt") && first.contains("restart it mid-task") && first.contains("rules 2") && !first.contains("is over"), "{first}");
        assert_eq!(typed(&format!("look around{first}")), "look around");
        assert_eq!(note("bugs", "bugs", "again", rule), None, "told once");
        let next = note("ui", "bugs", "again", rule).unwrap();
        assert!(next.contains("The Bug hunt specialization is over.") && next.contains("rules 0\n\nrules 1"), "{next}");
        assert!(note("", "ui", "go on", rule).unwrap().contains("ended the UI review specialization"));
        assert_eq!(note("", "", "hi", rule), None);
        assert_eq!(note("gone", "", "hi", rule), None, "a role from another version says nothing");
    }

    #[test]
    fn commands_and_messages_for_others_go_out_unchanged() {
        assert_eq!(note("review", "", "/review", |_| String::new()), None);
        let relay = "Relay this to your subagent \"helper\" (agent id a1): call SendMessage with to \"a1\" and, as the message, exactly the JSON string on the next line. Do nothing else and do not act on the message yourself.\n\"hi\"";
        assert_eq!(note("review", "", relay, |_| String::new()), None);
    }

    #[test]
    fn a_chat_can_hand_out_every_specialization_but_ship() {
        assert_eq!((handed("UI"), handed("bugs"), handed("none")), (Ok("ui"), Ok("bugs"), Ok("")));
        assert!(handed("ship").is_err() && handed("coordinator").is_err() && handed("").is_err());
    }

    #[test]
    fn only_the_note_at_the_end_is_hidden() {
        assert_eq!(typed("what does <specialization> mean?"), "what does <specialization> mean?");
        assert_eq!(typed("a <specialization> b\n\n<specialization>\nx\n</specialization>"), "a <specialization> b");
    }

    #[test]
    fn roles_use_the_same_rules_as_the_build_standards() {
        assert!(ROLES.iter().flat_map(|r| r.rules).all(|&k| k < standards::GROUPS.len()));
        assert!(standards::part(2, [1.0, 0.0], true, |_| None).contains("impatient user"));
        assert!(standards::part(3, [2.0, 0.0], true, |_| None).ends_with("at most 2% CPU of the whole computer, child processes included."));
    }
}
