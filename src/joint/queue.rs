use serde_json::{Value, json};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MINUTES: u64 = 20;
pub const MOST_MINUTES: u64 = 120;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub window: String,
    pub chat: String,
    pub title: String,
    pub what: String,
    pub limit: u64,
    pub asked: u64,
    pub began: u64,
}

impl Place {
    pub fn until(&self) -> u64 {
        self.began + self.limit
    }

    pub fn minutes_left(&self, now: u64) -> u64 {
        self.until().saturating_sub(now).div_ceil(60)
    }

    fn save(&self) -> Value {
        json!({"window": self.window, "chat": self.chat, "title": self.title, "what": self.what, "limit": self.limit, "asked": self.asked, "began": self.began})
    }

    fn load(v: &Value) -> Option<Place> {
        let text = |k: &str| v[k].as_str().map(String::from);
        let n = |k: &str| v[k].as_u64();
        Some(Place { window: text("window")?, chat: text("chat")?, title: text("title")?, what: text("what")?, limit: n("limit")?, asked: n("asked")?, began: n("began")? })
    }
}

pub fn settle(list: &mut Vec<Place>, places: usize, now: u64, dead: &dyn Fn(&str) -> bool) {
    list.retain(|p| !dead(&p.window) && (p.began == 0 || now < p.until()));
    let running = list.iter().filter(|p| p.began > 0).count();
    list.iter_mut().filter(|p| p.began == 0).take(places.max(1).saturating_sub(running)).for_each(|p| p.began = now);
}

pub struct Queue {
    dir: PathBuf,
    pub window: String,
    _alive: File,
}

impl Queue {
    pub fn open(dir: &Path) -> Result<Queue, String> {
        let window = crate::agents::driver::uuid();
        let make = || {
            std::fs::create_dir_all(dir)?;
            let f = File::create(dir.join(format!("{window}.live")))?;
            f.lock()?;
            Ok(f)
        };
        let alive = make().map_err(|e: std::io::Error| format!("Nova could not open its queue: {e}"))?;
        Ok(Queue { dir: dir.into(), window, _alive: alive })
    }

    fn dead(&self, window: &str) -> bool {
        let path = self.dir.join(format!("{window}.live"));
        if window == self.window {
            return false;
        }
        let Ok(f) = OpenOptions::new().write(true).open(&path) else { return !path.exists() };
        let free = f.try_lock().is_ok();
        drop(f);
        if free {
            _ = std::fs::remove_file(path);
        }
        free
    }

    pub fn with<T>(&self, places: usize, now: u64, change: impl FnOnce(&mut Vec<Place>) -> T) -> Result<(T, Vec<Place>), String> {
        let gate = OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join("lock")).map_err(|e| format!("Nova could not open its queue: {e}"))?;
        for i in 0.. {
            match gate.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if i < 100 => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => return Err(format!("Nova could not reach its queue: {e}")),
            }
        }
        let file = self.dir.join("heavy.json");
        let had: Vec<Place> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| Some(v.as_array()?.iter().filter_map(Place::load).collect())).unwrap_or_default();
        let mut list = had.clone();
        let dead = |w: &str| self.dead(w);
        settle(&mut list, places, now, &dead);
        let out = change(&mut list);
        settle(&mut list, places, now, &dead);
        if list != had {
            let fresh = self.dir.join("heavy.new");
            let text = Value::Array(list.iter().map(Place::save).collect()).to_string();
            std::fs::write(&fresh, text).and_then(|()| std::fs::rename(&fresh, &file)).map_err(|e| format!("Nova could not save its queue: {e}"))?;
        }
        Ok((out, list))
    }

    pub fn take(&self, chat: &str, title: &str, what: &str, minutes: u64, places: usize, now: u64) -> Result<Vec<Place>, String> {
        let new = Place { window: self.window.clone(), chat: chat.into(), title: title.into(), what: what.into(), limit: minutes.clamp(1, MOST_MINUTES) * 60, asked: now, began: 0 };
        let add = |list: &mut Vec<Place>| {
            if !list.iter().any(|p| p.chat == chat) {
                list.push(new);
            }
        };
        self.with(places, now, add).map(|r| r.1)
    }

    pub fn renew(&self, chat: &str, places: usize, now: u64) -> Result<(Option<Place>, Vec<Place>), String> {
        let again = |list: &mut Vec<Place>| {
            let mine = list.iter_mut().find(|p| p.window == self.window && p.chat == chat && p.began > 0)?;
            mine.began = now;
            Some(mine.clone())
        };
        self.with(places, now, again)
    }

    pub fn rename(&self, from: &str, to: &str, places: usize, now: u64) -> Result<((), Vec<Place>), String> {
        self.with(places, now, |list| list.iter_mut().filter(|p| p.window == self.window && p.chat == from).for_each(|p| p.chat = to.into()))
    }

    pub fn free(&self, chats: &[String], places: usize, now: u64) -> Result<(bool, Vec<Place>), String> {
        let drop = |list: &mut Vec<Place>| {
            let before = list.len();
            list.retain(|p| p.window != self.window || !chats.contains(&p.chat));
            list.len() < before
        };
        self.with(places, now, drop)
    }
}

pub fn ahead(list: &[Place], chat: &str) -> Option<usize> {
    let at = list.iter().position(|p| p.chat == chat)?;
    Some(if list[at].began > 0 { 0 } else { list[..at].iter().filter(|p| p.began == 0).count() + 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_holder_a_late_one_and_a_freed_place_all_let_the_next_one_in() {
        let dir = std::env::temp_dir().join(format!("nova-queue-{}", crate::agents::driver::uuid()));
        let (one, two) = (Queue::open(&dir).unwrap(), Queue::open(&dir).unwrap());
        let order = |l: &[Place]| l.iter().map(|p| (p.chat.clone(), p.began > 0)).collect::<Vec<_>>();
        let is = |all: &[(&str, bool)]| all.iter().map(|(c, r)| (c.to_string(), *r)).collect::<Vec<_>>();
        one.take("a", "A", "cargo build", 20, 1, 100).unwrap();
        let list = two.take("b", "B", "cargo test", 20, 1, 110).unwrap();
        assert_eq!((order(&list), ahead(&list, "a"), ahead(&list, "b")), (is(&[("a", true), ("b", false)]), Some(0), Some(1)));
        assert_eq!(order(&two.take("b", "B", "again", 20, 1, 111).unwrap()).len(), 2, "one place per chat");
        assert!(!two.free(&["a".into()], 1, 112).unwrap().0, "nobody frees another window's place");
        drop(one);
        assert_eq!(order(&two.with(1, 120, |_| ()).unwrap().1), is(&[("b", true)]), "a window that ended without a word");
        let list = two.take("c", "C", "npm test", 20, 1, 130).unwrap();
        assert_eq!(ahead(&list, "c"), Some(1));
        assert_eq!(list[0].minutes_left(120 + 18 * 60), 2, "asking again does not start the time again");
        assert!(two.renew("c", 1, 131).unwrap().0.is_none(), "it still waits");
        assert_eq!(two.renew("b", 1, 121).unwrap().0.unwrap().until(), 121 + 20 * 60, "told late, it has its whole time");
        two.rename("b", "b2", 1, 120).unwrap();
        two.rename("b2", "b", 1, 120).unwrap();
        two.renew("b", 1, 120).unwrap();
        assert_eq!(order(&two.with(1, 120 + 20 * 60, |_| ()).unwrap().1), is(&[("c", true)]), "its time ran out");
        two.take("d", "D", "x", 20, 1, 1330).unwrap();
        assert_eq!(order(&two.free(&["c".into()], 1, 1340).unwrap().1), is(&[("d", true)]));
        assert_eq!(order(&two.take("e", "E", "x", 20, 2, 1341).unwrap()), is(&[("d", true), ("e", true)]), "two places at once");
        std::fs::write(dir.join("heavy.json"), "not json").unwrap();
        assert!(two.with(1, 1350, |_| ()).unwrap().1.is_empty(), "a broken file starts empty");
        drop(two);
        _ = std::fs::remove_dir_all(&dir);
    }
}
