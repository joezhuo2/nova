use crate::config::Project;
use crate::usage::Transcript;

const DAY: i64 = 86_400;

fn plain(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = p.trim_end_matches('/');
    if cfg!(windows) { p.to_lowercase() } else { p.to_string() }
}

pub fn limits(p: &Project) -> [Option<f64>; 2] {
    p.budget.each_ref().map(|b| b.parse().ok().filter(|n| *n > 0.0))
}

pub fn spent(files: &[Transcript], folder: &str, now: u64, offset: i64) -> [f64; 2] {
    let today = (now as i64 + offset).div_euclid(DAY);
    let (_, _, date) = crate::usage::civil(today);
    let (day, month) = ((today * DAY - offset) as u64, ((today - date + 1) * DAY - offset) as u64);
    let root = plain(folder);
    let inside = |p: &str| plain(p).strip_prefix(&root).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let (mut out, mut seen) = ([0.0; 2], std::collections::HashSet::new());
    for r in files.iter().filter(|t| inside(&t.project)).flat_map(|t| &t.replies).filter(|r| r.at >= month) {
        if !seen.insert(r.id) {
            continue;
        }
        let cost = crate::cost::priced(&r.model, &r.tokens);
        out[1] += cost;
        out[0] += if r.at >= day { cost } else { 0.0 };
    }
    out
}

pub fn over(p: &Project, [day, month]: [f64; 2]) -> Option<String> {
    let [daily, monthly] = limits(p);
    let said = |spent: f64, most: f64, word: &str, back: &str| format!("reached its {word} budget: about ${spent:.2} of ${most}. Chats there wait until {back}, or raise it in the project's Settings tab");
    monthly.filter(|m| month >= *m).map(|m| said(month, m, "monthly", "next month")).or_else(|| daily.filter(|d| day >= *d).map(|d| said(day, d, "daily", "tomorrow")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{Reply, Tokens};

    #[test]
    fn a_budget_counts_the_folder_s_own_replies_of_this_day_and_month() {
        let now = 1_800_000_000 / 86_400 * 86_400 + 3_600;
        let id = std::cell::Cell::new(0);
        let reply = |at, n| Reply { id: id.replace(id.get() + 1), at, model: "claude-opus-5-5".into(), tokens: Tokens { output: n, ..Tokens::default() } };
        let one = crate::cost::priced("claude-opus-5-5", &Tokens { output: 1_000_000, ..Tokens::default() });
        assert!(one > 0.0);
        let chat = |project: &str, replies| Transcript { project: project.into(), replies, ..Transcript::default() };
        let files = [
            chat("/w/app", vec![reply(now - 60, 1_000_000), reply(now - 80_000, 1_000_000), reply(now - 40 * 86_400, 1_000_000)]),
            chat("/w/app/.claude/worktrees/x", vec![reply(now - 60, 1_000_000)]),
            chat("/w/apple", vec![reply(now - 60, 1_000_000)]),
        ];
        let files = [files.as_slice(), &files[..1]].concat();
        let [day, month] = spent(&files, "/w/app/", now, 0);
        assert!((day - 2.0 * one).abs() < 1e-6 && (month - 3.0 * one).abs() < 1e-6, "{day} {month} {one}");
        assert!((spent(&files, "/w/app", now, -7_200)[0] - 3.0 * one).abs() < 1e-6, "the day starts at local midnight");
        let p = |d: &str, m: &str| Project { budget: [d.into(), m.into()], ..Project::default() };
        assert!(over(&p("5", ""), [5.0, 9.0]).unwrap().contains("daily") && over(&p("5", "9"), [5.0, 9.0]).unwrap().contains("monthly"));
        assert_eq!((over(&p("", ""), [50.0, 90.0]), over(&p("50", "100"), [5.0, 9.0])), (None, None));
    }
}
