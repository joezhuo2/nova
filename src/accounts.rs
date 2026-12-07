use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CREDUI_FLAGS_ALWAYS_SHOW_UI, CREDUI_FLAGS_DO_NOT_PERSIST, CREDUI_FLAGS_GENERIC_CREDENTIALS, CREDUI_INFOW,
    CredDeleteW, CredFree, CredReadW, CredUIPromptForCredentialsW, CredWriteW,
};

pub const DEFAULT: &str = "Claude subscription";
pub const KINDS: [&str; 4] = ["Claude login", "API key", "Bedrock", "Vertex"];
const HEAD: &str = "# Nova account: ";
const KEY_TARGET: &str = "nova/";

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub name: String,
    pub kind: String,
}

fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("nova").join("accounts"))
}

fn file(name: &str) -> Option<PathBuf> {
    Some(dir()?.join(format!("{name}.env")))
}

pub fn folder() -> Option<PathBuf> {
    dir()
}

/// Letters, digits, spaces, dashes and underscores, so a name is a safe file name.
pub fn clean(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect::<String>().trim().to_string()
}

fn kind_of(text: &str) -> String {
    text.lines().next().and_then(|l| l.strip_prefix(HEAD)).unwrap_or("Env profile").trim().to_string()
}

/// The default subscription first, then every account file by name.
pub fn list() -> Vec<Account> {
    let mut found: Vec<Account> = dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            (path.extension()? == "env").then_some(())?;
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Account { kind: kind_of(&std::fs::read_to_string(&path).ok()?), name })
        })
        .collect();
    found.sort_by_key(|a| a.name.to_lowercase());
    found.insert(0, Account { name: DEFAULT.into(), kind: "Subscription".into() });
    found
}

/// Every Claude config folder in use: `~/.claude`, then the CLAUDE_CONFIG_DIR of Nova's own environment and of each account.
pub fn config_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = std::env::home_dir().map(|h| h.join(".claude")).into_iter().collect();
    let accounts = list().into_iter().filter_map(|a| std::fs::read_to_string(file(&a.name)?).ok()).flat_map(|t| crate::config::env_vars(&t));
    for (_, dir) in crate::config::launch_env().into_iter().chain(accounts).filter(|(k, _)| k == "CLAUDE_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    roots
}

/// The variables an account sets for the agents Nova starts.
pub fn env(name: Option<&str>) -> Vec<(String, String)> {
    let Some(name) = name.filter(|n| *n != DEFAULT) else { return Vec::new() };
    let Some(text) = file(name).and_then(|f| std::fs::read_to_string(f).ok()) else { return Vec::new() };
    let mut vars = crate::config::env_vars(&text);
    if kind_of(&text) == "API key" {
        vars.extend(read_key(name).map(|k| ("ANTHROPIC_API_KEY".to_string(), k)));
    }
    vars
}

fn template(kind: &str, name: &str) -> Option<String> {
    let body = match kind {
        "Claude login" => format!("CLAUDE_CONFIG_DIR={}\n", dir()?.join(name).display()),
        "API key" => format!("# The key is kept in Windows Credential Manager as {KEY_TARGET}{name}\n"),
        "Bedrock" => "CLAUDE_CODE_USE_BEDROCK=1\nAWS_REGION=us-east-1\nAWS_PROFILE=default\n".into(),
        _ => "CLAUDE_CODE_USE_VERTEX=1\nCLOUD_ML_REGION=us-east5\nANTHROPIC_VERTEX_PROJECT_ID=your-project-id\n".into(),
    };
    Some(format!("{HEAD}{kind}\n{body}"))
}

/// Writes a new account file; a name already taken gets a number after it.
pub fn create(kind: &str, name: &str) -> Result<(String, PathBuf), String> {
    let base = Some(clean(name)).filter(|n| !n.is_empty() && n != DEFAULT).unwrap_or_else(|| kind.to_string());
    let taken: Vec<String> = list().into_iter().map(|a| a.name.to_lowercase()).collect();
    let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or(base);
    let (Some(path), Some(text)) = (file(&name), template(kind, &name)) else { return Err("APPDATA is not set".into()) };
    _ = path.parent().map(std::fs::create_dir_all);
    std::fs::write(&path, text).map_err(|e| format!("Could not save the account: {e}"))?;
    Ok((name, path))
}

/// Deletes an account's file and stored key; a login's folder stays.
pub fn remove(name: &str) {
    if let Some(f) = file(name) {
        _ = std::fs::remove_file(f);
    }
    let target = wide(&format!("{KEY_TARGET}{name}"));
    unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn read_key(name: &str) -> Option<String> {
    let target = wide(&format!("{KEY_TARGET}{name}"));
    let mut cred: *mut CREDENTIALW = null_mut();
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) } == 0 {
        return None;
    }
    let key = unsafe { std::slice::from_raw_parts((*cred).CredentialBlob, (*cred).CredentialBlobSize as usize) };
    let key = String::from_utf8(key.to_vec()).ok();
    unsafe { CredFree(cred as *const _) };
    key
}

fn write_key(name: &str, key: &str) -> bool {
    let (mut target, mut user) = (wide(&format!("{KEY_TARGET}{name}")), wide(name));
    let mut blob = key.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: user.as_mut_ptr(),
        ..Default::default()
    };
    let ok = unsafe { CredWriteW(&cred, 0) } != 0;
    blob.fill(0);
    ok
}

/// Windows' own credential prompt asks for a name and the key, which goes to Credential Manager; blocks, so call it off the UI thread.
pub fn prompt_api_key() -> Result<Option<String>, String> {
    let (caption, message) = (wide("Nova: add an API key"), wide("User name names this account. Paste your Anthropic API key as the password; it is kept in Windows Credential Manager."));
    let info = CREDUI_INFOW { cbSize: size_of::<CREDUI_INFOW>() as u32, hwndParent: null_mut(), pszMessageText: message.as_ptr(), pszCaptionText: caption.as_ptr(), hbmBanner: null_mut() };
    let target = wide("Nova API key");
    let (mut user, mut pass) = (vec![0u16; 514], vec![0u16; 1281]);
    user[..7].copy_from_slice(&"API key".encode_utf16().collect::<Vec<_>>());
    let mut save = 0;
    let flags = CREDUI_FLAGS_GENERIC_CREDENTIALS | CREDUI_FLAGS_ALWAYS_SHOW_UI | CREDUI_FLAGS_DO_NOT_PERSIST;
    let err = unsafe { CredUIPromptForCredentialsW(&info, target.as_ptr(), null(), 0, user.as_mut_ptr(), user.len() as u32, pass.as_mut_ptr(), pass.len() as u32, &mut save, flags) };
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
    let (name, key) = (text(&user), text(&pass).trim().to_string());
    pass.fill(0);
    match err {
        0 if key.is_empty() => Err("No key was given".into()),
        0 => {
            let (name, path) = create("API key", &name)?;
            if write_key(&name, &key) {
                Ok(Some(name))
            } else {
                _ = std::fs::remove_file(path);
                Err("Could not save the key in Credential Manager".into())
            }
        }
        1223 => Ok(None),
        e => Err(format!("The credential prompt failed ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_and_kinds_read_from_the_head_line() {
        assert_eq!(clean(" Work key: 2/.. "), "Work key 2");
        assert_eq!(kind_of(&template("Bedrock", "b").unwrap()), "Bedrock");
        assert_eq!(kind_of("FOO=1"), "Env profile");
        assert!(template("Claude login", "Work").unwrap().contains("CLAUDE_CONFIG_DIR="));
        assert!(env(Some(DEFAULT)).is_empty() && env(None).is_empty());
    }

    #[test]
    #[ignore = "writes to Windows Credential Manager"]
    fn keys_round_trip_through_credential_manager() {
        let name = "nova-selftest";
        assert!(write_key(name, "sk-ant-test-ü"));
        assert_eq!(read_key(name).as_deref(), Some("sk-ant-test-ü"));
        remove(name);
        assert_eq!(read_key(name), None);
    }
}
