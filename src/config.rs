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
    pub alert_permission: bool,
    pub alert_finished: bool,
    pub reduced_motion: Option<bool>,
    pub adaptive_frame_rate: bool,
    pub alert_sound: bool,
    pub tray_notice: bool,
    pub auto_update: bool,
    pub hover_tips: bool,
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            model: "claude-fable-5-2".into(),
            effort: "high".into(),
            mode: "auto".into(),
            folder: None,
            recent: Vec::new(),
            alert_permission: true,
            alert_finished: true,
            reduced_motion: None,
            adaptive_frame_rate: true,
            alert_sound: true,
            tray_notice: false,
            auto_update: true,
            hover_tips: true,
            window: None,
            maximized: false,
        }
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
    let flag = |k: &str, default| t.get(k).and_then(Value::as_bool).unwrap_or(default);
    (c.alert_permission, c.alert_finished, c.maximized) = (flag("alert_permission", true), flag("alert_finished", true), flag("maximized", false));
    c.reduced_motion = t.get("reduced_motion").and_then(Value::as_bool);
    (c.adaptive_frame_rate, c.alert_sound, c.tray_notice) = (flag("adaptive_frame_rate", true), flag("alert_sound", true), flag("tray_notice", false));
    (c.auto_update, c.hover_tips) = (flag("auto_update", true), flag("hover_tips", true));
    let numbers: Option<Vec<i32>> = t.get("window").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_integer()?.try_into().ok()).collect());
    c.window = numbers.and_then(|n| n.try_into().ok());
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
    t.insert("alert_permission".into(), Value::Boolean(c.alert_permission));
    t.insert("alert_finished".into(), Value::Boolean(c.alert_finished));
    if let Some(on) = c.reduced_motion {
        t.insert("reduced_motion".into(), Value::Boolean(on));
    }
    t.insert("adaptive_frame_rate".into(), Value::Boolean(c.adaptive_frame_rate));
    t.insert("alert_sound".into(), Value::Boolean(c.alert_sound));
    t.insert("tray_notice".into(), Value::Boolean(c.tray_notice));
    t.insert("auto_update".into(), Value::Boolean(c.auto_update));
    t.insert("hover_tips".into(), Value::Boolean(c.hover_tips));
    if let Some(w) = c.window {
        t.insert("window".into(), Value::Array(w.iter().map(|&n| Value::Integer(n.into())).collect()));
    }
    t.insert("maximized".into(), Value::Boolean(c.maximized));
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
        (c.alert_finished, c.reduced_motion, c.window, c.maximized) = (false, Some(true), Some([-1200, 40, 1280, 800]), true);
        (c.adaptive_frame_rate, c.alert_sound, c.tray_notice, c.hover_tips) = (false, false, true, false);
        assert_eq!(parse(&render(&c)), c);
        assert_eq!(parse("window = [1, 2, 3]").window, None, "a short window list is ignored");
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
