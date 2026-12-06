#![allow(dead_code)]
use std::path::PathBuf;
use toml::{Table, Value};

const RECENT_MAX: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub model: String,
    pub effort: String,
    pub mode: String,
    pub folder: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config { model: "claude-fable-5-2".into(), effort: "high".into(), mode: "auto".into(), folder: None, recent: Vec::new() }
    }
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("nova").join("config.toml"))
}

fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let Ok(t) = text.parse::<Table>() else { return c };
    let text_of = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
    c.model = text_of("model").unwrap_or(c.model);
    c.effort = text_of("effort").unwrap_or(c.effort);
    c.mode = text_of("mode").unwrap_or(c.mode);
    c.folder = text_of("folder").map(PathBuf::from);
    if let Some(list) = t.get("recent").and_then(Value::as_array) {
        c.recent = list.iter().filter_map(Value::as_str).map(PathBuf::from).take(RECENT_MAX).collect();
    }
    c
}

fn render(c: &Config) -> String {
    let path = |p: &PathBuf| Value::String(p.to_string_lossy().into_owned());
    let mut t = Table::new();
    t.insert("model".into(), Value::String(c.model.clone()));
    t.insert("effort".into(), Value::String(c.effort.clone()));
    t.insert("mode".into(), Value::String(c.mode.clone()));
    if let Some(f) = &c.folder {
        t.insert("folder".into(), path(f));
    }
    t.insert("recent".into(), Value::Array(c.recent.iter().map(path).collect()));
    t.to_string()
}

impl Config {
    pub fn load() -> Config {
        config_path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Config::default, |s| parse(&s))
    }

    pub fn save(&self) {
        let Some(p) = config_path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, render(self));
    }

    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(f) = &folder {
            self.recent.retain(|r| r != f);
            self.recent.insert(0, f.clone());
            self.recent.truncate(RECENT_MAX);
        }
        self.folder = folder;
    }
}

pub fn scratch_dir() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = base.join("nova").join("scratch").join(format!("{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_gives_defaults() {
        let c = parse("");
        assert_eq!(c, Config::default());
        assert_eq!((c.model.as_str(), c.effort.as_str(), c.mode.as_str()), ("claude-fable-5-2", "high", "auto"));
        assert_eq!(parse("not [valid"), Config::default());
    }

    #[test]
    fn round_trips_awkward_paths() {
        let mut c = Config::default();
        c.model = "claude-opus-4".into();
        c.set_folder(Some(PathBuf::from("C:\\Users\\Joe's Stuff\\my project")));
        assert_eq!(parse(&render(&c)), c);
    }

    #[test]
    fn set_folder_orders_dedupes_and_caps() {
        let mut c = Config::default();
        for i in 0..10 {
            c.set_folder(Some(PathBuf::from(format!("f{i}"))));
        }
        assert_eq!(c.recent.len(), 8);
        assert_eq!(c.recent[0], PathBuf::from("f9"));
        c.set_folder(Some(PathBuf::from("f5")));
        assert_eq!(c.recent[0], PathBuf::from("f5"));
        assert_eq!(c.recent.iter().filter(|p| **p == PathBuf::from("f5")).count(), 1);
        assert_eq!(c.recent.len(), 8);
        c.set_folder(None);
        assert_eq!(c.folder, None);
        assert_eq!(c.recent.len(), 8);
    }
}
