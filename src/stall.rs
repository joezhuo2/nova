use std::cell::RefCell;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_millis(400);
const PART: Duration = Duration::from_millis(50);
const MOST: usize = 100;

#[derive(Default)]
struct Seen {
    depth: usize,
    parts: Vec<(usize, &'static str, Duration)>,
    told: usize,
    aside: Duration,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
}

pub struct Step(&'static str, Instant, Duration);

pub fn step(name: &'static str) -> Step {
    let aside = SEEN.with_borrow_mut(|s| {
        s.depth += 1;
        s.aside
    });
    Step(name, Instant::now(), aside)
}

/// Runs what waits for the user, such as a file dialog: its time is not a stall.
pub fn aside<T>(f: impl FnOnce() -> T) -> T {
    let (at, before) = (Instant::now(), SEEN.with_borrow(|s| s.aside));
    let done = f();
    SEEN.with_borrow_mut(|s| s.aside = before + at.elapsed());
    done
}

fn told(parts: &[(usize, &'static str, Duration)]) -> String {
    let secs = |d: Duration| format!("{:.2} s", d.as_secs_f32());
    let (last, inner) = parts.split_last().expect("the outermost step is always there");
    let inner: Vec<String> = inner.iter().map(|(depth, name, took)| format!("{}{name} {}", "> ".repeat(depth - 1), secs(*took))).collect();
    format!("The window stood still for {} in {}{}{}", secs(last.2), last.1, if inner.is_empty() { "" } else { ": " }, inner.join(", "))
}

fn ended(name: &'static str, took: Duration) -> Option<String> {
    SEEN.with_borrow_mut(|s| {
        s.depth -= 1;
        if took >= PART {
            s.parts.push((s.depth, name, took));
        }
        if s.depth > 0 {
            return None;
        }
        let parts = std::mem::take(&mut s.parts);
        (took >= LONG && s.told < MOST).then(|| {
            s.told += 1;
            told(&parts)
        })
    })
}

impl Step {
    fn took(&self) -> Duration {
        self.1.elapsed().saturating_sub(SEEN.with_borrow(|s| s.aside) - self.2)
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        if let Some(said) = ended(self.0, self.took()) {
            std::thread::spawn(move || crate::crash::log(&said));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_the_user_looks_at_is_no_stall() {
        let open = step("an action");
        aside(|| std::thread::sleep(PART * 2));
        assert!(open.took() < PART);
        std::thread::sleep(PART);
        assert!(open.took() >= PART);
    }

    #[test]
    fn a_long_stall_names_its_slow_steps_and_a_short_one_says_nothing() {
        let ms = Duration::from_millis;
        SEEN.with_borrow_mut(|s| s.depth = 3);
        assert_eq!(ended("folders", ms(900)), None);
        assert_eq!(ended("poll", ms(950)), None);
        assert_eq!(ended("frame", ms(1000)).as_deref(), Some("The window stood still for 1.00 s in frame: > folders 0.90 s, poll 0.95 s"));
        SEEN.with_borrow_mut(|s| s.depth = 2);
        assert_eq!(ended("draw", ms(300)), None);
        assert_eq!(ended("frame", ms(310)), None);
        SEEN.with_borrow_mut(|s| s.depth = 1);
        assert_eq!(ended("frame", LONG).as_deref(), Some("The window stood still for 0.40 s in frame"), "the short stall before it left nothing behind");
    }
}
