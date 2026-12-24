use std::path::PathBuf;

pub struct Group {
    pub id: &'static str,
    pub name: &'static str,
    pub tip: &'static str,
    text: &'static str,
}

const HEAD: &str = "# Build standards
When you build or change an app, page or other interface, hold to these without being asked. Skip them for any other task. The project's own written standards win where they differ.";
const CHECK: &str = "- Before you finish";
const TARGETS: &str = "{targets}";

pub const GROUPS: [Group; 4] = [
    Group {
        id: "spacing",
        name: "Spacing and text",
        tip: "One spacing scale, the same padding for the same kind of card, and no clutter",
        text: "Spacing and text:
- Use the project's spacing scale. If it has none, define one in one place (4, 8, 12, 16, 24 and 32 px) and use nothing between its steps.
- The same kind of card, row, button or field has the same padding, height and corner radius everywhere, with equal padding left and right. Text never sits against an edge.
- Leave less space inside a group than between groups, and start everything in one block at the same left edge.
- Show each fact once, and leave out anything the screen does not need.",
    },
    Group {
        id: "states",
        name: "States",
        tip: "Hover, focus, empty, error, long text, small windows and every theme are looked at before the work is done",
        text: "States:
- Every control has a hover, keyboard focus, pressed and disabled look. Every view has a loading, empty and failed look. A button with only an icon has a tooltip.
- Text that does not fit wraps or ends in an ellipsis. Nothing covers something else, and nothing jumps or flickers when it opens, loads or changes.
- Before you finish, run the app and look at what you changed with the longest text, hundreds of items, no items, the smallest window (phone width for a web page) and every theme the app has. Fix what you see. If you cannot run it, say so.",
    },
    Group {
        id: "reliability",
        name: "Reliability",
        tip: "Nothing typed is lost, state survives a restart, nothing freezes the window, and every failure says so",
        text: "Reliability:
- Nothing the user typed or chose is lost when they switch views, close and reopen, or restart.
- Every failure shows a short message with what happened and what to do. Broken or missing saved data never stops the app from opening.
- Slow work never freezes the window, and a second click while it runs does no harm.
- Before you finish, use the running app like an impatient user: restart it mid-task, switch views quickly, click twice, enter odd input. Fix what breaks.",
    },
    Group {
        id: "performance",
        name: "Performance",
        tip: "No work while idle, only what is visible is drawn, and idle CPU and memory are measured before the work is done",
        text: "Performance:
- Do no work while idle: no polling where an event exists, and no timer, redraw or animation when nothing changed or the window is hidden.
- Keep slow work off the interface thread. Draw only the visible part of a long list, and do not rebuild it on every keystroke.
- Load only what the first view needs, and add a library only when it saves real work.
- Before you finish, measure idle CPU and memory and report both.{targets}",
    },
];

pub fn path(k: usize) -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("standards").join(format!("{}.md", GROUPS[k].id)))
}

pub fn edited(k: usize) -> Option<String> {
    let text = std::fs::read_to_string(path(k)?).ok()?.replace("\r\n", "\n");
    Some(text.trim().to_string()).filter(|t| !t.is_empty() && t != GROUPS[k].text)
}

pub fn editable(k: usize) -> Option<PathBuf> {
    let path = path(k)?;
    if !path.exists() {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, GROUPS[k].text).ok()?;
    }
    Some(path)
}

fn thousands(text: &str) -> bool {
    let whole = text.split('.').next().unwrap_or(text);
    let mut groups = whole.split(',');
    let first = groups.next().is_some_and(|g| (1..=3).contains(&g.len()) && !g.starts_with('0'));
    first && whole.contains(',') && groups.all(|g| g.len() == 3)
}

pub fn target(text: &str, memory: bool) -> Option<f64> {
    let text = text.trim();
    text.replace(',', if memory && thousands(text) { "" } else { "." }).parse().ok().and_then(sane)
}

pub fn sane(n: f64) -> Option<f64> {
    (n.is_finite() && n >= 0.0).then(|| ((n * 100.0).round() / 100.0).clamp(if n > 0.0 { 0.01 } else { 0.0 }, 999_999.0))
}

pub fn part(k: usize, [cpu, memory]: [f64; 2], checks: bool, own: impl Fn(usize) -> Option<String>) -> String {
    let limits = [(cpu > 0.0).then(|| format!("{cpu}% CPU of the whole computer")), (memory > 0.0).then(|| format!("{memory} MB of memory"))];
    let limits: Vec<String> = limits.into_iter().flatten().collect();
    let targets = if limits.is_empty() { String::new() } else { format!(" Aim for at most {}, child processes included.", limits.join(" and ")) };
    let text = own(k).unwrap_or_else(|| GROUPS[k].text.into()).replace(TARGETS, &targets);
    text.lines().filter(|l| checks || !l.trim_start().starts_with(CHECK)).collect::<Vec<_>>().join("\n")
}

pub fn text(on: impl Fn(&str) -> bool, targets: [f64; 2], checks: bool, own: impl Fn(usize) -> Option<String>) -> String {
    let parts: Vec<String> = (0..GROUPS.len()).filter(|&k| on(GROUPS[k].id)).map(|k| part(k, targets, checks, &own)).collect();
    if parts.is_empty() { String::new() } else { format!("{HEAD}\n\n{}", parts.join("\n\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comma_before_three_digits_groups_thousands_in_the_memory_target_only() {
        let memory = ["1,500", "12,000", "1,500.5", "0,3", "1,5", "0,300", "1.500", "1,50,000", "1,5000"].map(|t| target(t, true));
        assert_eq!(memory, [Some(1500.0), Some(12_000.0), Some(1500.5), Some(0.3), Some(1.5), Some(0.3), Some(1.5), None, Some(1.5)]);
        assert_eq!(target("1,500", false), Some(1.5));
    }

    #[test]
    fn the_text_has_the_groups_that_are_on_the_targets_and_the_users_own_rules() {
        let all = text(|_| true, [1.0, 200.0], true, |_| None);
        assert!(all.starts_with(HEAD) && GROUPS.iter().all(|g| all.contains(&format!("\n\n{}:\n", g.name))), "{all}");
        assert!(all.ends_with("report both. Aim for at most 1% CPU of the whole computer and 200 MB of memory, child processes included."), "{all}");
        assert!(text(|_| true, [0.0, 200.0], true, |_| None).ends_with("Aim for at most 200 MB of memory, child processes included."));
        assert!(text(|_| true, [0.0; 2], true, |_| None).ends_with("report both."), "0 only measures");
        let quiet = text(|_| true, [1.0, 200.0], false, |_| None);
        assert!(!quiet.contains("Before you finish") && !quiet.contains(TARGETS) && quiet.contains("no polling"), "Eco and Feather add no checks: {quiet}");
        let own = text(|id| id == "states", [1.0, 0.0], true, |k| (k == 1).then(|| "Mine:\n- Dark only.".into()));
        assert_eq!(own, format!("{HEAD}\n\nMine:\n- Dark only."));
        assert_eq!(text(|_| false, [1.0, 200.0], true, |_| None), "", "nothing on, nothing said");
        assert!(text(|_| true, [0.3, 12.5], true, |_| None).contains("0.3% CPU of the whole computer and 12.5 MB of memory"));
    }

    #[test]
    fn a_target_takes_decimals_and_refuses_what_is_no_number() {
        assert_eq!(["0.3", "0,3", "2", "2.0", "1.", ".5", " 7 ", "0", "0.001"].map(|t| target(t, false)), [0.3, 0.3, 2.0, 2.0, 1.0, 0.5, 7.0, 0.0, 0.01].map(Some));
        assert_eq!(["", ",", ".", "1.2.3", "-1", "nan", "inf", "x"].map(|t| target(t, false)), [None; 8]);
        assert_eq!((target("99999999999999999999", false), target("2.0", false).map(|n| n.to_string())), (Some(999_999.0), Some("2".into())));
    }
}
