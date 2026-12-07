use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ci {
    Passing,
    Failing,
    Pending,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pr {
    pub number: u64,
    pub url: String,
    pub open: bool,
    pub ci: Option<Ci>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repo {
    pub branch: String,
    pub main_branch: String,
    pub changed: usize,
    pub main_root: Option<PathBuf>,
    pub pr: Option<Pr>,
}

#[derive(Default)]
pub struct Repos {
    pub demo: Option<Repo>,
    found: Arc<Mutex<HashMap<PathBuf, Option<Repo>>>>,
    asked: HashMap<PathBuf, Instant>,
}

impl Repos {
    pub fn get(&mut self, folder: &Path) -> Option<Repo> {
        if self.demo.is_some() || cfg!(test) || folder.as_os_str().is_empty() {
            return self.demo.clone();
        }
        if self.asked.get(folder).is_none_or(|t| t.elapsed() > EVERY) {
            self.asked.insert(folder.into(), Instant::now());
            let (found, folder) = (self.found.clone(), folder.to_path_buf());
            std::thread::spawn(move || {
                let repo = read(&folder);
                found.lock().unwrap().insert(folder, repo);
            });
        }
        self.found.lock().unwrap().get(folder).cloned().flatten()
    }

    pub fn refresh(&mut self, folder: &Path) {
        self.asked.remove(folder);
    }
}

fn run(folder: &Path, program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(folder);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn read(folder: &Path) -> Option<Repo> {
    let status = run(folder, "git", &["status", "--porcelain=v1", "--branch"])?;
    let mut lines = status.lines();
    let head = lines.next().unwrap_or_default().trim_start_matches("## ");
    let branch = head.split("...").next().unwrap_or_default().trim_start_matches("No commits yet on ").to_string();
    let dirs = run(folder, "git", &["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"]).unwrap_or_default();
    let dirs: Vec<&str> = dirs.lines().collect();
    let main_root = match dirs[..] {
        [own, common] if Path::new(own) != Path::new(common) => Path::new(common).parent().map(Path::to_path_buf),
        _ => None,
    };
    let main_branch = run(folder, "git", &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).map_or("main".into(), |r| r.trim_start_matches("origin/").to_string());
    let pr = run(folder, "gh", &["pr", "view", "--json", "number,url,state,statusCheckRollup"]).and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| pr(&v));
    Some(Repo { branch, main_branch, changed: lines.count(), main_root, pr })
}

pub fn pr(v: &Value) -> Option<Pr> {
    let checks = v["statusCheckRollup"].as_array().map_or(&[][..], Vec::as_slice);
    Some(Pr { number: v["number"].as_u64()?, url: v["url"].as_str().unwrap_or_default().into(), open: v["state"] == "OPEN", ci: ci(checks) })
}

fn ci(checks: &[Value]) -> Option<Ci> {
    let word = |c: &Value, k: &str| c[k].as_str().unwrap_or_default().to_uppercase();
    let failed = |c: &Value| ["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"].iter().any(|w| word(c, "conclusion") == *w || word(c, "state") == *w);
    let waiting = |c: &Value| if c.get("state").is_some_and(|s| !s.is_null()) { ["PENDING", "EXPECTED"].contains(&word(c, "state").as_str()) } else { word(c, "status") != "COMPLETED" };
    match checks {
        [] => None,
        c if c.iter().any(failed) => Some(Ci::Failing),
        c if c.iter().any(waiting) => Some(Ci::Pending),
        _ => Some(Ci::Passing),
    }
}

pub fn remove_worktree(main_root: &Path, folder: &Path) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("worktree").arg("remove").arg(folder).current_dir(main_root);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn check_rollups_become_one_ci_state() {
        let run = |status: &str, conclusion: &str| json!({"__typename": "CheckRun", "status": status, "conclusion": conclusion});
        let ctx = |state: &str| json!({"__typename": "StatusContext", "state": state});
        assert_eq!(ci(&[]), None);
        assert_eq!(ci(&[run("COMPLETED", "SUCCESS"), ctx("SUCCESS")]), Some(Ci::Passing));
        assert_eq!(ci(&[run("IN_PROGRESS", ""), run("COMPLETED", "SUCCESS")]), Some(Ci::Pending));
        assert_eq!(ci(&[run("IN_PROGRESS", ""), run("COMPLETED", "FAILURE")]), Some(Ci::Failing), "a failure wins over a running check");
        assert_eq!(ci(&[ctx("PENDING")]), Some(Ci::Pending));
        let p = pr(&json!({"number": 12, "url": "u", "state": "OPEN", "statusCheckRollup": [ctx("ERROR")]})).unwrap();
        assert_eq!((p.number, p.open, p.ci), (12, true, Some(Ci::Failing)));
    }
}
