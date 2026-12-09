use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub type Saved = HashMap<String, Vec<PathBuf>>;

pub fn resolve(arg: &str, folder: &Path, home: &Path) -> Result<PathBuf, String> {
    let arg = arg.trim().trim_matches('"');
    let dir = match arg.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\'])) {
        Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => folder.join(arg),
    };
    let dir: PathBuf = dir.components().collect();
    if dir.is_dir() { Ok(dir) } else { Err(format!("{} is not a folder", dir.display())) }
}

// a folder in the flag settings layer can be taken away again live, one passed with --add-dir or --settings at launch cannot
pub fn request(dirs: &[PathBuf]) -> Value {
    json!({"subtype": "apply_flag_settings", "settings": {"permissions": {"additionalDirectories": dirs}}})
}

fn file() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("nova").join("dirs.json"))
}

pub fn load() -> Saved {
    let saved: Saved = file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    saved.into_iter().map(|(id, dirs)| (id, dirs.into_iter().filter(|d| d.is_absolute()).collect::<Vec<_>>())).filter(|s| !s.1.is_empty()).collect()
}

pub fn save(saved: &Saved) {
    if let Some(f) = file() {
        _ = f.parent().map(std::fs::create_dir_all);
        _ = std::fs::write(f, serde_json::to_string(saved).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_found_from_home_from_the_chat_folder_or_as_given() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let elsewhere = root.join("src").join("ui");
        assert_eq!(resolve("~/src", &elsewhere, root), Ok(root.join("src")));
        assert_eq!(resolve("~", &elsewhere, root).map(|d| d.display().to_string()), Ok(root.display().to_string()), "no trailing separator");
        assert_eq!(resolve("agents", &root.join("src"), root), Ok(root.join("src").join("agents")));
        assert_eq!(resolve(&format!("\"{}\"", root.join("src").display()), &elsewhere, root), Ok(root.join("src")));
        assert!(resolve("Cargo.toml", root, root).is_err_and(|e| e.ends_with("is not a folder")), "a file is not a folder");
        assert!(resolve("~nobody", root, root).is_err(), "only ~ and ~/ mean home");
        assert!(resolve("missing-folder", root, root).is_err());
    }

    #[test]
    fn the_folders_go_to_the_flag_settings_layer() {
        let r = request(&[PathBuf::from(r"C:\work")]);
        assert_eq!((r["subtype"].as_str(), r["settings"]["permissions"]["additionalDirectories"][0].as_str()), (Some("apply_flag_settings"), Some(r"C:\work")));
    }
}
