use super::bar::remaining;
use crate::agents::Window;
use std::collections::{HashMap, VecDeque};

const RECENT: u64 = 3600;
const LEAST: u64 = 900;
const DAY: u64 = 86400;
const MOVED: u64 = 600;

#[derive(Default)]
struct Seen {
    resets: u64,
    points: VecDeque<(u64, f64)>,
}

#[derive(Default)]
pub struct Pace(HashMap<String, Seen>);

fn length(name: &str) -> Option<u64> {
    let digits = name.len() - name.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let n: u64 = name[..digits].parse().ok()?;
    match &name[digits..] {
        "h" => Some(n * 3600),
        "d" => Some(n * DAY),
        _ => None,
    }
}

pub fn clock(at: u64, offset: i64) -> String {
    let mins = (at as i64 + offset).rem_euclid(DAY as i64) / 60;
    let (h, m) = (mins / 60, mins % 60);
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
}

impl Pace {
    fn left(&mut self, key: &str, long: u64, w: Window, now: u64) -> Option<u64> {
        let s = self.0.entry(key.into()).or_default();
        if w.resets_at.abs_diff(s.resets) > MOVED || s.points.back().is_some_and(|p| w.used < p.1) {
            *s = Seen { resets: w.resets_at, ..Seen::default() };
        }
        if s.points.back().is_none_or(|p| p.1 != w.used) {
            s.points.push_back((now, w.used));
        }
        while s.points.get(1).is_some_and(|p| p.0 + RECENT <= now) {
            s.points.pop_front();
        }
        if w.used >= 1.0 || w.resets_at <= now {
            return None;
        }
        let first = s.points.front().map(|p| (p.0.max(now.saturating_sub(RECENT)), p.1))?;
        let recent = (long <= DAY && now - first.0 >= LEAST).then(|| (w.used - first.1, now - first.0));
        let (used, took) = recent.unwrap_or((w.used, long.saturating_sub(w.resets_at - now)));
        if took < LEAST || used <= 0.0 {
            return (took >= LEAST).then_some(u64::MAX);
        }
        Some(((1.0 - w.used) * took as f64 / used).round() as u64)
    }

    pub fn said(&mut self, set: &str, windows: &[(&str, u64, Window)], now: u64, offset: i64) -> Option<String> {
        let mut known = false;
        let mut soon: Option<(u64, &str)> = None;
        for (name, long, w) in windows {
            let Some(left) = self.left(&format!("{set}:{name}"), *long, *w, now) else { continue };
            known = true;
            if left < w.resets_at - now && soon.is_none_or(|s| left < s.0) {
                soon = Some((left, name));
            }
        }
        match soon {
            Some((left, name)) if left < DAY => Some(format!("At this pace {name} is full in {}, at {}", remaining(left), clock(now + left, offset))),
            Some((left, name)) => Some(format!("At this pace {name} is full in {}", remaining(left))),
            None => known.then(|| "At this pace it lasts until the reset".into()),
        }
    }

    pub fn of(&mut self, set: &str, usage: Option<crate::agents::Usage>, limits: Option<&crate::agents::limits::Limits>, now: u64) -> Option<String> {
        let mut windows: Vec<(&str, u64, Window)> = limits.into_iter().flatten().filter_map(|(name, w)| Some((name.as_str(), length(name)?, *w))).collect();
        if let Some(u) = usage {
            windows.extend([("5h", 5 * 3600, u.five_hour), ("7d", 7 * DAY, u.seven_day)]);
            windows.extend(u.fable.map(|f| ("Fable", 7 * DAY, f)));
        }
        self.said(set, &windows, now, crate::platform::utc_offset())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_limit_to_run_out_is_told_from_the_window_and_then_from_the_last_hour() {
        let (now, w) = (1_000_000, |used, left| Window { used, resets_at: 1_000_000 + left });
        let mut p = Pace::default();
        let two = |a, b| [("5h", 5 * 3600, a), ("7d", 7 * DAY, b)];
        assert_eq!(p.said("a", &two(w(0.5, 3 * 3600), w(0.1, DAY)), now, 0).unwrap(), format!("At this pace 5h is full in 2h00m, at {}", clock(now + 7200, 0)));
        assert_eq!(p.said("b", &two(w(0.2, 3600), w(0.1, DAY)), now, 0).unwrap(), "At this pace it lasts until the reset");
        assert_eq!(p.said("c", &two(w(0.01, 5 * 3600 - 60), w(0.0, 7 * DAY)), now, 0), None, "too early to tell");
        let mut at = |used, secs: u64| p.left("5h", 5 * 3600, Window { used, resets_at: now + 7200 }, now + secs);
        at(0.2, 0);
        assert_eq!(at(0.6, 1800), Some(1800), "a burst counts for more than the quiet hours before it");
        assert_eq!(at(0.6, 6000), Some(u64::MAX), "an idle hour uses nothing");
        assert_eq!((length("5h"), length("30d"), length("Credits")), (Some(18000), Some(30 * DAY), None));
        assert_eq!([0, 13 * 3600 + 300, 12 * 3600].map(|t| clock(t, 0)), ["12:00 AM", "1:05 PM", "12:00 PM"]);
    }
}
