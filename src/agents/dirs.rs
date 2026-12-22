use crate::remote;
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

pub fn resolve_far(arg: &str, folder: &Path) -> Result<String, String> {
    let arg = arg.trim().trim_matches('"');
    let name = remote::name(folder).unwrap_or_default();
    let wanted = match arg.contains("://") {
        true => match remote::split(Path::new(arg)) {
            Some((r, f)) if remote::split(folder).is_some_and(|s| s.0 == r) => f,
            _ => return Err(format!("{arg} is not on {name}: this chat can only use folders on the machine it runs on")),
        },
        false => arg.to_string(),
    };
    let windows = wanted.starts_with("\\\\") || (wanted.as_bytes().get(1) == Some(&b':') && wanted.as_bytes()[0].is_ascii_alphabetic());
    match () {
        _ if windows => Err(format!("{wanted} is on this computer: this chat runs on {name} and can only use folders there")),
        _ if wanted.is_empty() || wanted.len() > 4096 || wanted.chars().any(char::is_control) => Err(format!("Type a folder on {name}, such as ~/code")),
        _ => Ok(wanted),
    }
}

pub fn shown(dir: &Path) -> String {
    remote::split(dir).map_or_else(|| dir.display().to_string(), |s| s.1)
}

// a folder in the flag settings layer can be taken away again live, one passed with --add-dir or --settings at launch cannot
pub fn request(dirs: &[PathBuf]) -> Value {
    let dirs: Vec<String> = dirs.iter().map(|d| remote::split(d).map_or_else(|| d.to_string_lossy().into_owned(), |s| s.1)).collect();
    json!({"subtype": "apply_flag_settings", "settings": {"permissions": {"additionalDirectories": dirs}}})
}

fn file() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("dirs.json"))
}

pub fn load() -> Saved {
    let saved: Saved = file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    saved.into_iter().map(|(id, dirs)| (id, dirs.into_iter().filter(|d| d.is_absolute() || remote::split(d).is_some()).collect::<Vec<_>>())).filter(|s| !s.1.is_empty()).collect()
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
        assert_eq!(request(&[PathBuf::from("wsl://Ubuntu/srv/a b")])["settings"]["permissions"]["additionalDirectories"][0], "/srv/a b", "a remote claude gets its own path");
    }

    #[test]
    fn a_remote_chat_takes_only_folders_of_its_own_machine() {
        let at = Path::new("ssh://joe@dev/srv/api");
        for (typed, wanted) in [("/srv/web", "/srv/web"), ("~/it's here", "~/it's here"), ("../web", "../web"), ("\"/a b\"", "/a b"), ("ssh://joe@dev/srv/web", "/srv/web")] {
            assert_eq!(resolve_far(typed, at).as_deref(), Ok(wanted));
        }
        for bad in ["ssh://joe@other/srv", "wsl://Ubuntu/srv", "ssh://joe@dev:2222/srv"] {
            assert!(resolve_far(bad, at).is_err_and(|e| e.contains("is not on joe@dev")), "{bad}");
        }
        for bad in [r"C:\work", "c:/work", r"\\wsl.localhost\Ubuntu\srv"] {
            assert!(resolve_far(bad, at).is_err_and(|e| e.contains("is on this computer")), "{bad}");
        }
        assert!(resolve_far("", at).is_err() && resolve_far("/a\nb", at).is_err());
    }
}
