use std::path::Path;
use toml::{Table, Value};

const MARK: &str = "nova_backup";
const NOTES: &str = "nova_md";
const HOME: &str = "~/";
const LEFT_OUT: [&str; 15] = ["message_pins", "account", "logins", "window", "maximized", "recent", "archived", "starred", "quiet_kept", "last_mode", "dashboard_known", "providers", "status_channel", "remote_folders", "microphone"];
const CHATS: [&str; 2] = ["coordinator", "threads"];

fn walk(v: Value, change: &impl Fn(String) -> String) -> Value {
    match v {
        Value::String(s) => Value::String(change(s)),
        Value::Array(a) => Value::Array(a.into_iter().map(|v| walk(v, change)).collect()),
        Value::Table(t) => Value::Table(t.into_iter().map(|(k, v)| (change(k), walk(v, change))).collect()),
        v => v,
    }
}

fn pack(config: &str, notes: Option<&str>, home: &str) -> Result<String, String> {
    let mut t: Table = config.parse().map_err(|_| "the settings file could not be read".to_string())?;
    t.retain(|k, _| !LEFT_OUT.contains(&k));
    if let Some(Value::Array(all)) = t.get_mut("servers") {
        all.retain(|s| s.get("url").and_then(Value::as_str).is_some_and(|u| !u.contains(['@', '?'])));
    }
    if let Some(Value::Array(all)) = t.get_mut("schedules") {
        all.retain(|s| s.get("chat").and_then(Value::as_str).is_none_or(str::is_empty));
    }
    if let Some(Value::Array(all)) = t.get_mut("projects") {
        all.iter_mut().filter_map(Value::as_table_mut).for_each(|p| p.retain(|k, _| !CHATS.contains(&k)));
    }
    let short = |s: String| match s.strip_prefix(home).filter(|r| !home.is_empty() && r.starts_with(['/', '\\'])) {
        Some(rest) => format!("{HOME}{}", rest[1..].replace('\\', "/")),
        None => s,
    };
    let Value::Table(mut t) = walk(Value::Table(t), &short) else { return Err("the settings file is empty".into()) };
    t.insert(MARK.into(), Value::Integer(1));
    if let Some(n) = notes.filter(|n| !n.trim().is_empty()) {
        t.insert(NOTES.into(), Value::String(n.into()));
    }
    toml::to_string(&t).map_err(|e| e.to_string())
}

fn unpack(saved: &str, config: &str, home: &str) -> Result<(String, Option<String>), String> {
    let mut t: Table = saved.parse().map_err(|_| "the file is not a Nova settings backup".to_string())?;
    match t.remove(MARK).and_then(|v| v.as_integer()) {
        Some(1) => {}
        Some(_) => return Err("the backup was made by a newer Nova: update this one first".into()),
        None => return Err("the file is not a Nova settings backup".into()),
    }
    let notes = t.remove(NOTES).and_then(|v| v.as_str().map(String::from));
    t.retain(|k, _| !LEFT_OUT.contains(&k));
    let slash = if home.contains('\\') { "\\" } else { "/" };
    let long = |s: String| match s.strip_prefix(HOME) {
        Some(rest) => format!("{home}{slash}{}", rest.replace('/', slash)),
        None => s,
    };
    let Value::Table(t) = walk(Value::Table(t), &long) else { return Err("the backup is empty".into()) };
    let mut now: Table = config.parse().unwrap_or_default();
    let own: Vec<Table> = now.get("projects").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_table().cloned()).collect();
    for (k, mut v) in t {
        if k == "projects"
            && let Some(all) = v.as_array_mut()
        {
            for p in all.iter_mut().filter_map(Value::as_table_mut) {
                let here = own.iter().find(|o| o.get("folder") == p.get("folder"));
                for key in CHATS {
                    p.remove(key);
                    p.extend(here.and_then(|o| o.get(key)).map(|v| (key.to_string(), v.clone())));
                }
            }
            all.extend(own.iter().filter(|o| !all.iter().any(|p| p.get("folder") == o.get("folder"))).cloned().map(Value::Table).collect::<Vec<_>>());
        }
        now.insert(k, v);
    }
    Ok((toml::to_string(&now).map_err(|e| e.to_string())?, notes))
}

fn home() -> String {
    std::env::home_dir().map_or(String::new(), |h| h.display().to_string())
}

pub fn save(to: &Path) -> Result<(), String> {
    let dir = crate::config::dir().ok_or(crate::config::DIR_UNSET)?;
    let config = std::fs::read_to_string(dir.join("config.toml")).map_err(|e| format!("config.toml: {e}"))?;
    let notes = std::fs::read_to_string(dir.join(crate::instructions::FILE)).ok();
    crate::config::write_whole(to, &pack(&config, notes.as_deref(), &home())?).map_err(|e| e.to_string())
}

pub fn restore(from: &Path) -> Result<(), String> {
    let dir = crate::config::dir().ok_or(crate::config::DIR_UNSET)?;
    let (file, notes_file) = (dir.join("config.toml"), dir.join(crate::instructions::FILE));
    let config = std::fs::read_to_string(&file).unwrap_or_default();
    let (next, notes) = unpack(&std::fs::read_to_string(from).map_err(|e| e.to_string())?, &config, &home())?;
    let keep = |path: &Path| match path.is_file() {
        true => std::fs::copy(path, path.with_extension(format!("before-{}", crate::context::now()))).map(|_| ()).map_err(|e| format!("could not keep a copy of {}: {e}", path.display())),
        false => Ok(()),
    };
    keep(&file)?;
    if let Some(n) = &notes {
        keep(&notes_file)?;
        crate::config::write_whole(&notes_file, n).map_err(|e| e.to_string())?;
    }
    crate::config::write_whole(&file, &next).map_err(|e| e.to_string())?;
    crate::config::freeze(&file);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_leaves_out_logins_and_chats_and_moves_to_another_home() {
        let old = "theme = 'x'\naccount = 'me'\nfolder = '/home/a/code'\n[logins]\nclaude = 'me'\n[hotkeys]\neffort = 'Alt+Q'\n[[projects]]\nname = 'P'\nfolder = '/home/a/code'\ncoordinator = 'chat1'\n[[schedules]]\nprompt = 'x'\nchat = 'chat1'\n[[servers]]\nname = 's'\nurl = 'http://me:pw@box'\n";
        let saved = pack(old, Some("Be brief"), "/home/a").unwrap();
        assert!(!["'me'", "\"me\"", "chat1", "pw@", "/home/a"].iter().any(|w| saved.contains(w)), "{saved}");
        let now = "theme = 'y'\naccount = 'you'\n[[projects]]\nname = 'Old'\nfolder = '/home/b/code'\ncoordinator = 'chat2'\n[[projects]]\nname = 'Own'\nfolder = '/home/b/own'\n";
        let (next, notes) = unpack(&saved, now, "/home/b").unwrap();
        let t: Table = next.parse().unwrap();
        assert_eq!((t["theme"].as_str(), t["account"].as_str(), t["folder"].as_str()), (Some("x"), Some("you"), Some("/home/b/code")));
        let projects = t["projects"].as_array().unwrap();
        assert_eq!((projects[0]["name"].as_str(), projects[0]["coordinator"].as_str(), projects[1]["name"].as_str()), (Some("P"), Some("chat2"), Some("Own")));
        assert_eq!((t["hotkeys"]["effort"].as_str(), notes.as_deref()), (Some("Alt+Q"), Some("Be brief")));
        assert!(unpack("theme = 'x'", now, "/home/b").is_err());
    }
}
