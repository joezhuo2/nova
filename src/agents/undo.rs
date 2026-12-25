use crate::remote;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fate {
    #[default]
    Back,
    Recycle,
    Changed,
    Binary,
    Lost,
}

impl Fate {
    pub fn said(self, far: bool) -> &'static str {
        match self {
            Fate::Recycle if far => "this turn made it: moves to the trash there",
            Fate::Back => "goes back to how it was before this turn",
            Fate::Recycle => "this turn made it: moves to the Recycle Bin",
            Fate::Changed => "changed since this turn: left as it is",
            Fate::Binary => "binary: not undone",
            Fate::Lost => "no copy from before this turn: not undone",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub path: PathBuf,
    pub fate: Fate,
    pub before: Option<Vec<u8>>,
    pub now: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub items: Vec<Item>,
    pub turns: Vec<String>,
}

impl Plan {
    pub fn far(&self) -> bool {
        self.items.iter().any(|i| far(&i.path))
    }
}

#[derive(Debug, Default)]
pub struct Saved(Vec<(PathBuf, Option<Vec<u8>>, Option<Vec<u8>>)>);

fn far(path: &Path) -> bool {
    remote::split(path).is_some()
}

fn fetch(paths: &[PathBuf]) -> io::Result<HashMap<PathBuf, (Vec<u8>, u64)>> {
    if paths.first().is_some_and(|p| far(p)) {
        return remote::files(paths);
    }
    let stamp = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok(paths.iter().filter_map(|p| Some((p.clone(), (fs::read(p).ok()?, stamp(p))))).collect())
}

pub fn plan(roots: &[PathBuf], session: &str, turn: &str, folder: &Path) -> Option<Plan> {
    if let Some((r, _)) = remote::split(folder) {
        return plan_in(&remote::turn(folder, session, turn).ok()?, &r.path(&format!("~/.claude/file-history/{session}")), turn, folder).filter(|p| !p.items.is_empty());
    }
    let (root, transcript) = roots.iter().find_map(|r| Some((r, super::export::find_in(r, session)?)))?;
    plan_in(&fs::read_to_string(transcript).ok()?, &root.join("file-history").join(session), turn, folder).filter(|p| !p.items.is_empty())
}

pub fn plan_in(text: &str, history: &Path, turn: &str, folder: &Path) -> Option<Plan> {
    let snapshot = |v: &Value| v["type"] == "file-history-snapshot";
    let first = text.lines().position(|l| l.contains(turn) && l.contains("file-history-snapshot"))?;
    let mut lines: Vec<Value> = Vec::new();
    for v in text.lines().skip(first).filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let next = snapshot(&v) && v["messageId"] != turn && v["isSnapshotUpdate"] != true;
        lines.push(v);
        if next {
            break;
        }
    }
    let start = lines.iter().position(|v| snapshot(v) && v["messageId"] == turn)?;
    let end = lines.iter().skip(start).position(|v| snapshot(v) && v["messageId"] != turn && v["isSnapshotUpdate"] != true).map_or(lines.len(), |i| start + i);
    // a tool call may spell a Windows path with forward slashes, but Claude Code names the backup after the path with backslashes
    let away = far(folder);
    let full = |k: &str| {
        if away {
            return remote::locate(folder, k).filter(|_| !k.contains('\\')).unwrap_or_else(|| k.into());
        }
        let k = if cfg!(windows) { k.replace('/', "\\") } else { k.to_string() };
        if Path::new(&k).is_absolute() { PathBuf::from(k) } else { folder.join(k) }
    };
    let tracked = |v: &Value| -> Vec<(PathBuf, Option<String>)> { v["snapshot"]["trackedFileBackups"].as_object().into_iter().flatten().map(|(k, b)| (full(k), b["backupFileName"].as_str().map(String::from))).collect() };
    let during = &lines[start..end];
    let mut before = BTreeMap::new();
    for (k, b) in during.iter().filter(|v| snapshot(v) && v["messageId"] == turn).flat_map(tracked) {
        before.entry(k).or_insert(b);
    }
    let after: BTreeMap<PathBuf, Option<String>> = lines.get(end).map(tracked).unwrap_or_default().into_iter().collect();
    let mut paths: Vec<PathBuf> = during.iter().filter(|v| v["type"] == "user").filter_map(|v| v["toolUseResult"]["filePath"].as_str()).map(full).collect();
    paths.extend(after.iter().filter(|(k, b)| before.get(*k).is_none_or(|was| was.is_some() && b.is_none())).map(|(k, _)| k.clone()));
    paths.sort();
    paths.dedup();
    let mut made: BTreeMap<PathBuf, bool> = BTreeMap::new();
    for r in during.iter().map(|v| &v["toolUseResult"]) {
        if let Some(p) = r["filePath"].as_str() {
            made.entry(full(p)).or_insert(r["type"] == "create");
        }
    }
    let mut turns = vec![turn.to_string()];
    turns.extend(during.iter().filter(|v| v["type"] == "user" && super::parse::typed(&v["message"]["content"]).is_some()).filter_map(|v| v["uuid"].as_str().map(String::from)));
    let time = |v: &Value| v["timestamp"].as_str().or(v["snapshot"]["timestamp"].as_str()).and_then(super::parse::instant);
    let (ended, next) = (during.iter().filter_map(time).max().unwrap_or(0) + 2, lines.get(end).and_then(time).unwrap_or(u64::MAX));
    let first = |path: &Path| history.join(format!("{}@v1", backup(path)));
    let copies = [&before, &after].into_iter().flat_map(|m| paths.iter().filter_map(|p| Some(history.join(m.get(p)?.as_ref()?))));
    let mut wanted: Vec<PathBuf> = copies.chain(paths.iter().flat_map(|p| [p.clone(), first(p)])).filter(|p| far(p) == away).collect();
    wanted.sort();
    wanted.dedup();
    let files = fetch(&wanted).ok()?;
    let read = |at: &Path| files.get(at).map(|f| f.0.clone());
    let items = paths
        .into_iter()
        .filter_map(|path| {
            if far(&path) != away {
                return Some(Item { path, fate: Fate::Lost, ..Item::default() });
            }
            let now = read(&path);
            let then = match before.get(&path) {
                Some(Some(name)) => read(&history.join(name)).map(Some),
                Some(None) => Some(None),
                None => match read(&first(&path)) {
                    Some(b) => Some(Some(b)),
                    // a missing copy alone proves nothing: Claude Code leaves some edited files without one
                    None => made.get(&path).copied().unwrap_or(false).then_some(None),
                },
            };
            let Some(then) = then else { return Some(Item { path, fate: Fate::Lost, ..Item::default() }) };
            if then == now {
                return None;
            }
            let stamp = files.get(&path).map_or(0, |f| f.1);
            let later = match after.get(&path) {
                Some(Some(name)) => read(&history.join(name)).map(Some),
                Some(None) => Some(None),
                None => None,
            };
            let fate = if [&then, &now].iter().any(|b| b.as_deref().is_some_and(binary)) {
                Fate::Binary
            } else if later.is_some_and(|l| l != now) || (stamp > ended && stamp < next) {
                Fate::Changed
            } else if then.is_none() {
                Fate::Recycle
            } else {
                Fate::Back
            };
            Some(Item { path, fate, before: then, now })
        })
        .collect();
    Some(Plan { items, turns })
}

pub fn apply(plan: &Plan) -> (Saved, Vec<PathBuf>, String) {
    let (mut saved, mut done, mut tally) = (Vec::new(), Vec::new(), [0; 6]);
    let ours: Vec<PathBuf> = plan.items.iter().filter(|i| matches!(i.fate, Fate::Back | Fate::Recycle)).map(|i| i.path.clone()).collect();
    let files = fetch(&ours);
    for i in &plan.items {
        let fate = match (i.fate, &files) {
            (Fate::Back | Fate::Recycle, Ok(f)) if f.get(&i.path).map(|f| &f.0) != i.now.as_ref() => Fate::Changed,
            (f, _) => f,
        };
        let did = match fate {
            Fate::Back | Fate::Recycle if files.is_err() => Err(io::Error::other("not reached")),
            Fate::Back => write(&i.path, i.before.as_deref().unwrap_or_default()),
            Fate::Recycle => remove(&i.path),
            _ => {
                tally[fate as usize] += 1;
                continue;
            }
        };
        match did {
            Ok(()) => {
                tally[fate as usize] += 1;
                done.push(i.path.clone());
                saved.push((i.path.clone(), i.now.clone(), i.before.clone()));
            }
            Err(_) => tally[5] += 1,
        }
    }
    (Saved(saved), done, summary(&tally, plan.far()))
}

pub fn pretend(plan: &Plan) -> (Vec<PathBuf>, String) {
    let mut tally = [0; 6];
    plan.items.iter().for_each(|i| tally[i.fate as usize] += 1);
    (plan.items.iter().filter(|i| matches!(i.fate, Fate::Back | Fate::Recycle)).map(|i| i.path.clone()).collect(), summary(&tally, plan.far()))
}

pub fn put_back(saved: &Saved) -> (Vec<PathBuf>, String) {
    let (mut done, mut kept) = (Vec::new(), 0);
    let files = fetch(&saved.0.iter().map(|s| s.0.clone()).collect::<Vec<_>>());
    for (path, had, left) in &saved.0 {
        let did = match had {
            _ if files.as_ref().map_or(true, |f| f.get(path).map(|f| &f.0) != left.as_ref()) => Err(io::Error::other("changed since the undo")),
            Some(b) => write(path, b),
            None => remove(path),
        };
        if did.is_ok() { done.push(path.clone()) } else { kept += 1 }
    }
    let said = back_said(done.len(), kept);
    (done, said)
}

pub fn back_said(done: usize, kept: usize) -> String {
    let mut said = format!("Put back {} as the turn left them", files(done));
    if kept > 0 {
        said += &format!("; left {kept} changed since the undo");
    }
    said
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

fn summary(t: &[usize; 6], far: bool) -> String {
    let mut did = Vec::new();
    if t[0] > 0 {
        did.push(format!("put back {}", files(t[0])));
    }
    if t[1] > 0 {
        did.push(format!("moved {} to the {}", files(t[1]), if far { "trash there" } else { "Recycle Bin" }));
    }
    let left: Vec<String> = [(2, "changed since this turn"), (3, "binary"), (4, "with no copy from before"), (5, "that could not be written")].iter().filter(|(k, _)| t[*k] > 0).map(|(k, why)| format!("{} {why}", t[*k])).collect();
    let mut said = if did.is_empty() { "Undid no files".to_string() } else { did.join(" and ") };
    let first = said[..1].to_uppercase();
    said.replace_range(..1, &first);
    if !left.is_empty() {
        said += &format!("; left {}", left.join(", "));
    }
    said
}

fn binary(b: &[u8]) -> bool {
    !b.starts_with(&[0xFF, 0xFE]) && !b.starts_with(&[0xFE, 0xFF]) && b.iter().take(8000).any(|&c| c == 0)
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if far(path) {
        return remote::put(path, bytes);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_file_name(format!(".{}.nova-undo", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())));
    let keep = fs::metadata(path).map(|m| m.permissions());
    let fill = |mut f: fs::File| {
        f.write_all(bytes)?;
        if let Ok(p) = keep {
            f.set_permissions(p)?;
        }
        f.sync_all()
    };
    let done = fs::File::create(&tmp).and_then(fill).and_then(|_| fs::rename(&tmp, path));
    if done.is_err() {
        _ = fs::remove_file(&tmp);
    }
    done
}

fn remove(path: &Path) -> io::Result<()> {
    match cfg!(test) {
        _ if far(path) => remote::trash(path),
        true => fs::remove_file(path),
        false if crate::platform::recycle(path) => Ok(()),
        false => Err(io::Error::other("could not move it to the Recycle Bin")),
    }
}

fn backup(path: &Path) -> String {
    let data = remote::split(path).map_or_else(|| path.to_string_lossy().into_owned(), |s| s.1).into_bytes();
    sha256(&data)[..16].into()
}

pub fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend((data.len() as u64 * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..64 {
            w[i] = match i {
                0..16 => u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]),
                _ => {
                    let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                    let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                    w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1)
                }
            };
        }
        let mut v = h;
        for i in 0..64 {
            let t1 = v[7].wrapping_add(v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25)).wrapping_add((v[4] & v[5]) ^ (!v[4] & v[6])).wrapping_add(K[i]).wrapping_add(w[i]);
            let t2 = (v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22)).wrapping_add((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]));
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|w| format!("{w:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("nova-undo-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&base);
        let (work, history) = (base.join("work"), base.join("history"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&history).unwrap();
        (base, work, history)
    }

    fn snap(id: &str, files: &[(&str, Option<&str>)], at: &str) -> String {
        let tracked: serde_json::Map<String, Value> = files.iter().map(|(k, b)| (k.to_string(), serde_json::json!({"backupFileName": b, "version": 1}))).collect();
        serde_json::json!({"type": "file-history-snapshot", "messageId": id, "snapshot": {"messageId": id, "trackedFileBackups": tracked, "timestamp": at}, "isSnapshotUpdate": false}).to_string()
    }

    fn turn(work: &Path, history: &Path) -> String {
        let (edited, made) = (work.join("edited.txt"), work.join("made.txt"));
        fs::write(history.join(format!("{}@v1", backup(&edited))), b"one\r\ntwo\r\n").unwrap();
        fs::write(history.join("gonebackup@v1"), b"keep me\r\n").unwrap();
        fs::write(&edited, b"one\r\nTWO\r\n").unwrap();
        fs::write(&made, b"new\n").unwrap();
        let result = |p: &Path, kind: &str| serde_json::json!({"type": "user", "timestamp": "2020-01-01T00:00:05Z", "message": {"content": [{"type": "tool_result"}]}, "toolUseResult": {"type": kind, "filePath": p.to_string_lossy()}}).to_string();
        [
            snap("u0", &[("gone.txt", Some("gonebackup@v1"))], "2020-01-01T00:00:00Z"),
            serde_json::json!({"type": "user", "uuid": "u1", "timestamp": "2020-01-01T00:00:01Z", "message": {"content": "change things"}}).to_string(),
            snap("u1", &[("gone.txt", Some("gonebackup@v1"))], "2020-01-01T00:00:01Z"),
            result(&edited, "update"),
            result(&made, "create"),
            serde_json::json!({"type": "assistant", "timestamp": "2020-01-01T00:00:09Z", "message": {"content": []}}).to_string(),
        ]
        .join("\n")
            + "\n"
            + &snap("u2", &[("gone.txt", None), ("edited.txt", Some("x@v2")), ("made.txt", Some("y@v2"))], "2099-01-01T00:00:00Z")
    }

    fn old(path: &Path) {
        fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_803)).unwrap();
    }

    #[test]
    fn a_path_spelled_with_forward_slashes_still_finds_its_backup() {
        let (base, work, history) = fixture("slashes");
        let text = turn(&work, &history).replace("\\\\", "/");
        ["edited.txt", "made.txt"].iter().for_each(|f| old(&work.join(f)));
        let plan = plan_in(&text, &history, "u1", &work).unwrap();
        let fates: Vec<(PathBuf, Fate)> = plan.items.iter().map(|i| (i.path.clone(), i.fate)).collect();
        assert_eq!(fates, [(work.join("edited.txt"), Fate::Back), (work.join("gone.txt"), Fate::Back), (work.join("made.txt"), Fate::Recycle)]);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn backups_are_named_by_the_sha256_of_the_full_path() {
        assert_eq!(backup(Path::new("abc")), "ba7816bf8f01cfea");
        assert_eq!(backup(Path::new("wsl://Ubuntu/tmp/a b.txt")), "459bf27a3c2d4508", "a remote file by its path on that machine");
        assert_eq!(backup(Path::new(r"C:\Users\Joe\Documents\MultiAI\apps\web\src\lib\fixtures.ts")), "b83f8175270e1272");
    }

    #[test]
    fn a_turn_that_edits_creates_and_deletes_is_undone_exactly_and_the_undo_can_be_undone() {
        let (base, work, history) = fixture("exact");
        let text = turn(&work, &history);
        fs::write(history.join("x@v2"), b"one\r\nTWO\r\n").unwrap();
        fs::write(history.join("y@v2"), b"new\n").unwrap();
        ["edited.txt", "made.txt"].iter().for_each(|f| old(&work.join(f)));
        let plan = plan_in(&text, &history, "u1", &work).unwrap();
        let fates: Vec<(String, Fate)> = plan.items.iter().map(|i| (i.path.file_name().unwrap().to_string_lossy().into_owned(), i.fate)).collect();
        assert_eq!(fates, [("edited.txt".into(), Fate::Back), ("gone.txt".into(), Fate::Back), ("made.txt".into(), Fate::Recycle)]);
        let (saved, done, said) = apply(&plan);
        assert_eq!((done.len(), said.as_str()), (3, "Put back 2 files and moved 1 file to the Recycle Bin"));
        assert_eq!(fs::read(work.join("edited.txt")).unwrap(), b"one\r\ntwo\r\n", "CRLF comes back byte for byte");
        assert_eq!(fs::read(work.join("gone.txt")).unwrap(), b"keep me\r\n");
        assert!(!work.join("made.txt").exists());
        assert!(fs::read_dir(&work).unwrap().count() == 2, "no temp file is left behind");
        assert!(plan_in(&text, &history, "u1", &work).unwrap().items.is_empty(), "an undone turn has nothing left to undo");
        let (back, said) = put_back(&saved);
        assert_eq!((back.len(), said.as_str()), (3, "Put back 3 files as the turn left them"));
        assert_eq!(fs::read(work.join("edited.txt")).unwrap(), b"one\r\nTWO\r\n");
        assert_eq!(fs::read(work.join("made.txt")).unwrap(), b"new\n");
        assert!(!work.join("gone.txt").exists());
        _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_file_changed_after_the_turn_is_left_alone_and_reported() {
        let (base, work, history) = fixture("changed");
        let text = turn(&work, &history);
        fs::write(history.join("x@v2"), b"one\r\nTWO\r\n").unwrap();
        fs::write(work.join("made.txt"), b"new\nand mine\n").unwrap();
        old(&work.join("edited.txt"));
        let plan = plan_in(&text, &history, "u1", &work).unwrap();
        let fate = |name: &str| plan.items.iter().find(|i| i.path.ends_with(name)).map(|i| i.fate);
        assert_eq!((fate("edited.txt"), fate("made.txt")), (Some(Fate::Back), Some(Fate::Changed)), "a later edit shows against the next turn's copy");
        fs::write(work.join("edited.txt"), b"one\r\nTWO\r\nthree\r\n").unwrap();
        let (_, done, said) = apply(&plan);
        assert_eq!(said, "Put back 1 file; left 2 changed since this turn", "a file changed after planning is left alone too");
        assert_eq!(done, [work.join("gone.txt")]);
        assert_eq!(fs::read(work.join("made.txt")).unwrap(), b"new\nand mine\n");
        assert_eq!(fs::read(work.join("edited.txt")).unwrap(), b"one\r\nTWO\r\nthree\r\n");
        let last = text.rsplit_once('\n').unwrap().0;
        fs::write(work.join("edited.txt"), b"one\r\nTWO\r\n").unwrap();
        let plan = plan_in(last, &history, "u1", &work).unwrap();
        assert!(plan.items.iter().all(|i| i.fate == Fate::Changed), "with no later turn, a file written after the turn ended counts as changed");
        _ = fs::remove_dir_all(base);
    }

    #[test]
    fn binary_files_and_files_with_no_copy_are_reported_not_undone() {
        let (base, work, history) = fixture("binary");
        let (png, lost, bare) = (work.join("a.png"), work.join("b.txt"), work.join("c.txt"));
        fs::write(&bare, b"y").unwrap();
        fs::write(history.join(format!("{}@v1", backup(&png))), b"\x89PNG\0\0").unwrap();
        fs::write(&png, b"\x89PNG\0\x01").unwrap();
        let text = [snap("u1", &[("b.txt", Some("missing@v3"))], "2020-01-01T00:00:01Z"), format!(r#"{{"type":"user","toolUseResult":{{"filePath":{:?}}}}}"#, png.to_string_lossy()), format!(r#"{{"type":"user","toolUseResult":{{"filePath":{:?}}}}}"#, lost.to_string_lossy()), format!(r#"{{"type":"user","toolUseResult":{{"filePath":{:?}}}}}"#, bare.to_string_lossy())].join("\n");
        fs::write(&lost, b"x").unwrap();
        let plan = plan_in(&text, &history, "u1", &work).unwrap();
        assert_eq!(plan.items.iter().map(|i| i.fate).collect::<Vec<_>>(), [Fate::Binary, Fate::Lost, Fate::Lost], "an edited file with no copy is never taken for one the turn made");
        assert_eq!(apply(&plan).2, "Undid no files; left 1 binary, 2 with no copy from before");
        assert_eq!(fs::read(&bare).unwrap(), b"y");
        assert_eq!(fs::read(&png).unwrap(), b"\x89PNG\0\x01");
        _ = fs::remove_dir_all(base);
    }
}
