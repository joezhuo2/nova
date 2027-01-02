use serde_json::{Value, json};
use std::path::PathBuf;

const FILE: &str = "voice.json";
const PHRASES: usize = 200;
const SAID: usize = 8;
const SHORT: usize = 5;
const SURE: u64 = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habits {
    means: Vec<(String, String)>,
    keys: Vec<(String, String, String, u64)>,
    said: Vec<String>,
}

pub fn plain(said: &str) -> String {
    let said = said.to_lowercase().replace(['\'', '’'], "");
    said.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn file() -> Option<PathBuf> {
    crate::config::own_file(FILE).filter(|_| !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed))
}

impl Habits {
    pub fn load() -> Self {
        file().and_then(|f| std::fs::read_to_string(f).ok()).map_or_else(Self::default, |t| Self::read(&t))
    }

    fn read(text: &str) -> Self {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        let text = |v: &Value| v.as_str().map(String::from);
        Self {
            means: list("means").iter().filter_map(|m| Some((text(&m[0])?, text(&m[1])?))).collect(),
            keys: list("keys").iter().filter_map(|k| Some((text(&k[0])?, text(&k[1])?, text(&k[2])?, k[3].as_u64()?))).collect(),
            said: list("said").iter().filter_map(text).collect(),
        }
    }

    fn write(&self) -> String {
        json!({"means": self.means, "keys": self.keys, "said": self.said}).to_string()
    }

    pub fn save(&self) {
        if let Some(f) = file() {
            crate::config::save_whole(&f, &self.write());
        }
    }

    pub fn taught(&mut self, heard: &str) -> Option<String> {
        let lower = heard.to_lowercase();
        let heard = if lower.len() == heard.len() { heard } else { lower.as_str() };
        let at = lower.find("when i say ").filter(|at| *at < 12);
        if let Some((from, (mid, skip))) = at.map(|a| a + 11).and_then(|a| Some((a, [" i mean ", " it means "].iter().find_map(|m| Some((a + lower.get(a..)?.find(m)?, m.len())))?))) {
            let (say, mean) = (plain(&heard[from..mid]), heard[mid + skip..].trim().trim_matches(['.', '"', ',']).to_string());
            if say.is_empty() || mean.is_empty() {
                return Some("Say it as: when I say ship it, I mean press control enter".into());
            }
            self.means.retain(|m| m.0 != say);
            self.keys.retain(|k| k.0 != say);
            self.means.push((say.clone(), mean.clone()));
            self.means.drain(..self.means.len().saturating_sub(PHRASES));
            return Some(format!("Learned: “{say}” means “{mean}”"));
        }
        let words = plain(heard);
        let what = words.strip_prefix("forget ")?;
        if matches!(what, "everything" | "everything you learned" | "all my phrases") {
            *self = Self::default();
            return Some("Forgot every phrase you taught me".into());
        }
        let what = what.strip_prefix("the phrase ").unwrap_or(what);
        let before = self.means.len() + self.keys.len();
        self.means.retain(|m| m.0 != what);
        self.keys.retain(|k| k.0 != what);
        (self.means.len() + self.keys.len() < before).then(|| format!("Forgot “{what}”"))
    }

    pub fn meaning(&self, heard: &str) -> Option<&str> {
        let heard = plain(heard);
        self.means.iter().find(|m| m.0 == heard).map(|m| m.1.as_str())
    }

    pub fn quick(&self, heard: &str, app: &str) -> Option<&str> {
        let heard = plain(heard);
        self.keys.iter().find(|k| k.0 == heard && k.1 == app && k.3 >= SURE).map(|k| k.2.as_str())
    }

    pub fn did(&mut self, heard: &str, app: &str, keys: Option<&str>) {
        let words = plain(heard);
        self.said.push(heard.chars().take(200).collect());
        self.said.drain(..self.said.len().saturating_sub(SAID));
        let at = self.keys.iter().position(|k| k.0 == words && k.1 == app);
        match (at, keys.filter(|_| words.split(' ').count() <= SHORT)) {
            (Some(i), Some(keys)) if self.keys[i].2 == keys => self.keys[i].3 += 1,
            (Some(i), Some(keys)) => (self.keys[i].2, self.keys[i].3) = (keys.into(), 1),
            (Some(i), None) => _ = self.keys.remove(i),
            (None, Some(keys)) => self.keys.push((words, app.into(), keys.into(), 1)),
            (None, None) => {}
        }
        self.keys.drain(..self.keys.len().saturating_sub(PHRASES));
    }

    pub fn hint(&self) -> String {
        self.means.iter().rev().take(20).map(|m| m.0.as_str()).collect::<Vec<_>>().join(", ")
    }

    pub fn told(&self) -> String {
        let means: String = self.means.iter().rev().take(40).map(|(say, mean)| format!("\n- \"{say}\" means \"{mean}\"")).collect();
        let said: String = self.said.iter().map(|s| format!("\n- {s}")).collect();
        let part = |head: &str, list: String| if list.is_empty() { list } else { format!("\n\n{head}{list}") };
        part("The user's own phrases:", means) + &part("What the user asked before, oldest first (done already, for context only):", said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_is_taught_used_replaced_and_forgotten_by_voice() {
        let mut h = Habits::default();
        assert!(h.taught("When I say ship it, I mean press control enter.").unwrap().contains("ship it"));
        assert_eq!(h.meaning("Ship it!"), Some("press control enter"));
        h.taught("when I say ship it I mean press enter");
        assert_eq!((h.meaning("ship it"), h.means.len()), (Some("press enter"), 1));
        assert!(h.hint().contains("ship it") && h.told().contains("press enter"));
        assert_eq!(Habits::read(&h.write()), h);
        assert!(h.taught("Forget ship it.").is_some() && h.meaning("ship it").is_none());
        assert_eq!(h.taught("forget the milk"), None, "not a phrase it knows, so it is a request");
        assert_eq!(h.taught("tell Ana what I say when I mean it"), None);
        for broken in ["", "{", "[]", r#"{"means": 3, "keys": [[1]], "said": null}"#] {
            assert_eq!(Habits::read(broken), Habits::default(), "{broken}");
        }
    }

    #[test]
    fn the_same_key_twice_for_a_short_phrase_in_one_app_needs_no_model() {
        let mut h = Habits::default();
        h.did("Make it bold", "winword", Some("ctrl+b"));
        assert_eq!(h.quick("make it bold.", "winword"), None, "once can be luck");
        h.did("Make it bold.", "winword", Some("ctrl+b"));
        assert_eq!(h.quick("make it bold", "winword"), Some("ctrl+b"));
        assert_eq!(h.quick("make it bold", "chrome"), None, "another app has other keys");
        h.did("make it bold", "winword", Some("ctrl+shift+b"));
        assert_eq!(h.quick("make it bold", "winword"), None, "it changed, so it is learned again");
        h.did("make it bold", "winword", None);
        assert!(h.keys.is_empty());
        (0..20).for_each(|i| h.did(&format!("open report {i}"), "", None));
        assert_eq!(h.said.len(), SAID);
    }
}
