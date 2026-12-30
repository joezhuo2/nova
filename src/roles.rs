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
        tip: "Holds what it builds to the build standards and checks it before it is done. Asked to check, it goes through every view, state and window size and reports what is off, with numbers.",
        text: "- When you build or change an interface, hold to the rules below, and before you finish do the check that follows on what you changed and fix what it finds.
- When the user asks you to check or review, change nothing and report. The goal is every fault, not a good list. A normal check stops at about half of them.
- Read the code of the interface first and list every view, dialog, menu, control, state (empty, one, normal, hundreds, longest text, loading, failed, disabled, selected), theme and size (360, 768, 1280, 1920 px wide, and a low window). Check the whole table, not a sample.
- Measure with a script in the running app, do not judge by eye alone. In every view, theme and size: padding, height, corner, gap and font of all elements of the same kind side by side, and the odd one out; left and right edges that should line up; text that is cut off, runs over or lies under something; sideways scroll; contrast of every text and control (4.5 for text); what sits on top at the centre of each control; tap targets under 44 px on a phone; the last item when scrolled to the end; anything that moves when it opens, loads or changes.
- For every control: the look at rest, with the pointer on it, with keyboard focus, pressed and disabled, each compared with its siblings; its name for a screen reader and its tooltip. Then the keyboard alone: tab order, Enter, Escape, where the focus goes when a dialog opens and closes.
- Look at a screenshot of every view as well, for what a script does not see.
- Then go through the table again and look once more at each view, state and rule in the style sheet that has no finding. Go on until a whole pass adds nothing.
- Report every fault, worst first, one entry per cause: where it is, in which state, size or theme, what you measured, and what it should be. Never call something good from the code alone, and say which views you did not see.",
        rules: &[0, 1, 2, 3],
    },
    Role {
        id: "bugs",
        name: "Bug hunt",
        tip: "Goes through the code function by function, with a subagent per part when there is a lot of it, and reports each bug with the steps that show it. Fixes nothing unless you ask.",
        text: "- The goal is every bug a user can meet, not a good list. A normal hunt names about ten and stops with most of them still there. Change nothing unless the user asks for a fix, whatever the rules below say.
- Count the code in scope first. Up to about 3,000 lines: read all of it yourself, every line. More: cut it into parts of 1,500 to 2,500 lines that belong together, and start one subagent per part, all at once, each with this whole text, the files of its part and the README's promises. Each reads its part in full plus what it calls, and sends back only its findings. Do not hunt in those parts yourself meanwhile.
- Go function by function, not by impression. For each one ask: what if this runs twice, at the same moment, or is stopped halfway and started again; what if the order is turned around, or the thing was edited, renamed or deleted in between; none, one, thousands; empty, very long, quotes, line breaks, emoji, upper and lower case, a path with spaces; zero, negative, rounding, month end, time zone; a file, reply, process or storage that is broken, missing, full, slow or locked; an error that is dropped; an old copy still shown; what the call really does on each system when it fails; both ends of a value that disagree about its unit or format.
- A finding needs a trigger: the action, input or event that a real user meets, followed through the real code to the wrong result. Look for what would stop it before you write it down. If you can run the app, show it there with test data, never the user's own data. No style, no hardening tips, no \"could\".
- After the parts are in, look at the seams between them yourself: settings, saved data, events and state that one part writes and another reads. Then go back to every file with no finding and read it once more.
- Check the findings that would be embarrassing to get wrong, drop doubles, and report all the rest: numbered, worst first, two or three lines each with the place, the steps, what happens and what should happen. One cause per entry, and never shorten the list to look tidy.",
        rules: &[2],
    },
    Role {
        id: "performance",
        name: "Performance",
        tip: "Times every operation first, then removes each cost it finds, not only the biggest, with results, look and feel unchanged.",
        text: "- The goal is that nothing slow is left, not that the worst part got better. A normal pass fixes the largest cost and stops with most of the possible gain still there.
- First write one script outside the project that runs every operation a user has (start, each command or request, a change and then a read, saving), times each one and keeps its output. Use enough data that the slow parts show, but keep a whole pass under about 20 seconds: less data for the slow original, then the same data for both. Run it once on the original and keep the times and the output.
- Then read all of the code before you change any, and list every cost: work repeated per item, per query or per start, loops inside loops, parsing or reading the same thing twice, sorting everything for a few, copying, writing a whole file for one change, waiting one after the other, polling, holding everything in memory.
- For each operation ask what the least possible work is: an index, a cache with the right moment to drop it, a better algorithm, work done once, only when it is asked for, or not at all. What starting costs is often the largest part that is left: load only what the first answer needs, and read a large input in one pass with the cheapest parsing that gives the same result.
- Write all of it in one go, small costs too, then run the script: compare every output with the saved one and every time with the last. Profile what is now the slowest and go again. Two or three rounds are normal. Stop when a round gains less than a tenth.
- The outputs stay the same: look, order, rounding, messages and file formats, also after data was changed, added or deleted, with empty data and with odd input. Put those cases in the same script. Do not write a second test tool or run thousands of random cases.
- Report each operation before and after, measured the same way, and what is still slow and why. If the user only asks for a review, report the costs and change nothing.",
        rules: &[3],
    },
    Role {
        id: "review",
        name: "Review",
        tip: "Goes through the changes hunk by hunk, with a subagent per part when there are many, and lists every real problem, most important first.",
        text: "- Review the changes the user names, or else this branch and the uncommitted changes. The goal is every real problem, not a good list. A normal review of a large change names about ten and stops with most of them still there. Change nothing unless the user asks for a fix.
- Count the changed lines first. Up to about 1,500: read the whole diff yourself and then each changed file in full. More: cut the diff into parts of 800 to 1,500 changed lines that belong together, and start one subagent per part, all at once, each with this whole text, the branch and the files of its part. Each reads its part of the diff in full plus every caller and callee, and sends back only its findings.
- Go hunk by hunk, not by impression. For each one: what must it do, and what breaks it: none, one, the last, equal, negative, rounding; the wrong unit or time zone; an error in the middle of several steps, or one that is dropped; the same thing twice, at once, or after a restart; a retry; a missing transaction, lock or await; a default that changed; data and settings that are already saved; a check that was removed; work that grows with the data or blocks the window; what the call really does on each system.
- For every function, field, setting, message and return value that changed, find every place that uses it, also in files the diff does not touch, and check that both sides still agree. Read the tests as code under review: what they stopped checking and which new branch has none that matters.
- A finding needs a trigger that a real user meets, followed through the real code to the wrong result. Look for what would stop it before you write it down. No style, no hardening tips, no \"could\".
- After the parts are in, look at the seams between them yourself, then go back to every hunk with no finding once more.
- Drop doubles and report all the rest: numbered, most important first, two or three lines each with the place, the case that fails, what happens and the fix. One cause per entry, and never shorten the list to look tidy.",
        rules: &[],
    },
    Role {
        id: "security",
        name: "Security review",
        tip: "Follows everything a stranger can control through the code and lists each hole that can be reached, most serious first.",
        text: "- Review the changes the user names, or else this branch and the uncommitted changes, or the whole app if that is what they ask for. The goal is every hole that can really be reached, not a good list. A normal review names a few and stops with most of them still there. Change nothing unless the user asks for a fix.
- Count the code in scope first. Up to about 3,000 lines: read all of it yourself, every line, with the code it leans on. More: cut it into parts of 1,500 to 2,500 lines that belong together, and start one subagent per part, all at once, each with this whole text and the files of its part. Each reads its part in full plus what it calls, and sends back only its findings.
- List every way in (route, parameter, header, message, upload, file name, archive entry, repository or project content, link, clipboard, tool or program output, reply from a server, token, environment, setting) and who controls it: a stranger, a web page, another user, another program on the computer, a downloaded project.
- Take each way in through these: who may call it, and is that checked for this very object and account; which fields can the caller set that they should not; where does the value end up (query, shell, program arguments, path, address, header, page, log, pattern, file that is run or loaded later) and is it made safe for that place; how large, how many, how deep; used twice, at the same moment, after it expired or after access was taken away; can it be guessed; what do the reply, the error, the log and saved files give away and who can read them; is the other side checked before it is trusted; what happens when the check itself fails.
- For each helper that should protect, read what it really does and look for the input that gets past it. For each default, ask what an install with no settings gets.
- A finding needs an attacker, a way in and a gain, followed through the real code. Look for what would stop it before you write it down. No general hardening tips.
- After the parts are in, look at the seams between them yourself, then go back to every way in with no finding once more.
- Drop doubles and report all the rest: numbered, most serious first, two or three lines each with the place, who can use it and how, what they gain, how serious it is and the fix. One cause per entry, and never shorten the list to look tidy.",
        rules: &[],
    },
    Role {
        id: "ideas",
        name: "Ideas only",
        tip: "Reads the project's notes, numbers and code, then lists options with costs, risks and a first pick in the chat. Changes nothing.",
        text: "- Change no files, and run nothing that changes anything, until the user asks for the work.
- Read first: every note, decision, number and to-do in the project, then the code the question touches. Keep a list for yourself of each complaint, each number, each hard limit, each attempt that was dropped and why, each part that is half built or that nothing uses yet (a function, a table, a column, a setting), each kind of data that is too thin or unreliable to build on, and each pair of documents that disagree, where the newer one counts.
- Every line of that list must end up in your answer: in an option, among the ideas not worth doing, in the limits, or in the open questions. Go through it once more before you send, and also try what the user does on a phone or a small screen in the code, if the project has one.
- Start with what the facts say the real problem is, with the figures and where they are from, and what nobody has measured yet. Then one line with the hard limits that every option keeps to.
- Give 4 to 7 options that differ in kind, from an afternoon to a large step. For each, in a few short lines: what the user would notice, the file, function or table it builds on, the effort set against the time the project really has, the risk and what went wrong with something like it before, which limits, formats or contracts it touches and how they stay unchanged, and how to tell that it worked: which number, what it is today, what it should become, and where it would be recorded.
- Say which one to do first and which evidence makes it beat the others, in what order the rest follows, and the smallest version that would prove or kill it.
- Name the ideas that are not worth doing, each with the reason from the project's own history or limits, above all the obvious ones.
- End with the open questions whose answer would change your pick, and how to get each answer. Short lines, no repetition.",
        rules: &[],
    },
    Role {
        id: "ship",
        name: "Ship",
        tip: "Finishes the work and does all of the project's own release preparation, so only the release is left. Releases only when you ask.",
        text: "- Bring this work to the point where only the release itself is left, also when the user only says to finish it or wrap it up. That includes everything the project does before a release: read each document that says how it is worked on and released, and do all of its preparation steps, with the next version number its rules give, the changelog, the docs, and the files a script makes.
- Finish what is open first: to-dos and skipped tests that belong to this work, options without docs, debug output. Fix the cause, not the test. Run the full check the project uses for a release, not only the quick tests, and look at the change in the running app.
- Search the whole project for the old version number and for every name that changed, since the docs may not list each place.
- Keep secrets, local settings and changes that have nothing to do with this work out of the commit, and say which ones you left.
- Before you say it is ready, go through the project's release steps once more from the top and check each against the files, not from memory.
- Commit, push, tag, publish or release only what the user's message asks for. Say what is ready, what is not, and the exact steps that are left for the user.",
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
        assert!(first.contains("# Specialization: Bug hunt") && first.contains("every bug a user can meet") && first.contains("rules 2") && !first.contains("is over"), "{first}");
        assert_eq!(typed(&format!("look around{first}")), "look around");
        assert_eq!(note("bugs", "bugs", "again", rule), None, "told once");
        let next = note("ui", "bugs", "again", rule).unwrap();
        assert!(next.contains("The Bug hunt specialization is over.") && next.contains("rules 0\n\nrules 1\n\nrules 2\n\nrules 3"), "{next}");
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
