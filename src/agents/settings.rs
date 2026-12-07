use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const LEVELS: [&str; 3] = ["User", "Project", "Local"];
pub const LISTS: [&str; 4] = ["allow", "ask", "deny", "env"];

/// `user` is the account's CLAUDE_CONFIG_DIR, if it has one.
pub fn path(level: usize, folder: Option<&Path>, user: Option<&Path>) -> Option<PathBuf> {
    match level {
        0 => Some(user.map(Path::to_path_buf).or_else(|| Some(std::env::home_dir()?.join(".claude")))?.join("settings.json")),
        1 => Some(folder?.join(".claude").join("settings.json")),
        _ => Some(folder?.join(".claude").join("settings.local.json")),
    }
}

pub fn load(path: &Path) -> Result<Value, String> {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    match fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => match serde_json::from_str::<Value>(&s) {
            Ok(v) if v.is_object() => Ok(v),
            Ok(_) => Err(format!("{name} does not hold a JSON object")),
            Err(e) => Err(format!("{name} is not valid JSON: {e}")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("Could not read {name}: {e}")),
    }
}

pub fn save(path: &Path, v: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, path)).map_err(|e| format!("Could not save {}: {e}", path.display()))
}

/// Sets `keys` to `value`, or removes it and an object it leaves empty.
pub fn set(v: &mut Value, keys: &[&str], value: Option<Value>) {
    let Some((last, parents)) = keys.split_last() else { return };
    match value {
        Some(value) => {
            let mut at = v;
            for k in parents {
                if !at[*k].is_object() {
                    at[*k] = json!({});
                }
                at = &mut at[*k];
            }
            at[*last] = value;
        }
        None => {
            let pointer: String = parents.iter().map(|k| format!("/{k}")).collect();
            let Some(parent) = v.pointer_mut(&pointer).and_then(Value::as_object_mut) else { return };
            parent.remove(*last);
            if parent.is_empty() && !parents.is_empty() {
                set(v, parents, None);
            }
        }
    }
}

pub fn get<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().try_fold(v, |at, k| at.get(k))?.as_str()
}

/// The entries of list `k` of LISTS: permission rules, or env as `KEY=value`.
pub fn entries(v: &Value, k: usize) -> Vec<String> {
    match LISTS[k] {
        "env" => v["env"].as_object().map_or(Vec::new(), |m| m.iter().map(|(k, v)| format!("{k}={}", v.as_str().map_or(v.to_string(), str::to_string))).collect()),
        list => v["permissions"][list].as_array().map_or(Vec::new(), |a| a.iter().filter_map(|r| r.as_str().map(str::to_string)).collect()),
    }
}

pub fn add(v: &mut Value, k: usize, text: &str) -> Result<(), String> {
    match LISTS[k] {
        "env" => {
            let Some((key, value)) = text.split_once('=').filter(|(key, _)| !key.trim().is_empty()) else { return Err("Write it as KEY=value".into()) };
            set(v, &["env", key.trim()], Some(value.trim().into()));
        }
        list => {
            let mut rules: Vec<Value> = v["permissions"][list].as_array().cloned().unwrap_or_default();
            if !rules.iter().any(|r| r == text) {
                rules.push(text.into());
            }
            set(v, &["permissions", list], Some(rules.into()));
        }
    }
    Ok(())
}

pub fn remove(v: &mut Value, k: usize, i: usize) {
    match LISTS[k] {
        "env" => {
            if let Some(key) = v["env"].as_object().and_then(|m| m.keys().nth(i).cloned()) {
                set(v, &["env", &key], None);
            }
        }
        list => {
            let mut rules: Vec<Value> = v["permissions"][list].as_array().cloned().unwrap_or_default();
            if i < rules.len() {
                rules.remove(i);
            }
            set(v, &["permissions", list], (!rules.is_empty()).then(|| rules.into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_other_keys_and_drop_emptied_objects() {
        let mut v = json!({"hooks": {"Stop": []}, "model": "claude-opus-5-5", "permissions": {"allow": ["Bash(ls)"]}});
        set(&mut v, &["permissions", "defaultMode"], Some("plan".into()));
        add(&mut v, 0, "Bash(ls)").unwrap();
        add(&mut v, 2, "Read(.env)").unwrap();
        add(&mut v, 3, "FOO = bar=baz").unwrap();
        assert!(add(&mut v, 3, "nothing").is_err());
        assert_eq!(entries(&v, 0), ["Bash(ls)"]);
        assert_eq!(entries(&v, 3), ["FOO=bar=baz"]);
        assert_eq!(get(&v, &["permissions", "defaultMode"]), Some("plan"));
        remove(&mut v, 0, 0);
        remove(&mut v, 2, 0);
        set(&mut v, &["permissions", "defaultMode"], None);
        remove(&mut v, 3, 0);
        set(&mut v, &["model"], None);
        assert_eq!(v, json!({"hooks": {"Stop": []}}));
        let parsed: Value = serde_json::from_str(r#"{"z":1,"a":2}"#).unwrap();
        assert_eq!(serde_json::to_string(&parsed).unwrap(), r#"{"z":1,"a":2}"#, "key order survives a save");
    }
}
