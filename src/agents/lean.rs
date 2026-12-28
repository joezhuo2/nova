use super::watch::Loaded;
use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const HEAD: &str = concat!("nova ", env!("CARGO_PKG_VERSION"), " chats 1");

#[derive(Default)]
pub(super) struct Kept {
    file: Option<PathBuf>,
    old: HashMap<String, (u64, String)>,
    new: Vec<(String, u64, String)>,
}

fn sign(meta: std::io::Result<fs::Metadata>, to: &mut DefaultHasher) {
    let Ok(m) = meta else { return };
    (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok())).hash(to);
}

fn mark(path: &Path) -> u64 {
    let mut to = DefaultHasher::new();
    sign(fs::metadata(path), &mut to);
    let (dir, mut runs) = (path.with_extension(""), Vec::new());
    let mut list = |dir: &Path, runs: &mut Vec<PathBuf>| {
        let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
        all.sort_by_key(|e| e.file_name());
        for e in all {
            e.file_name().hash(&mut to);
            match e.file_type().is_ok_and(|t| t.is_dir()) {
                true => runs.push(e.path()),
                false => sign(e.metadata(), &mut to),
            }
        }
    };
    if dir.is_dir() {
        list(&dir.join("subagents"), &mut Vec::new());
        list(&dir.join("workflows"), &mut Vec::new());
        list(&dir.join("subagents").join("workflows"), &mut runs);
        runs.iter().for_each(|r| list(r, &mut Vec::new()));
    }
    to.finish()
}

fn lines(file: &Path) -> HashMap<String, (u64, String)> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return HashMap::new();
    }
    let part = |l: &str| {
        let (mark, rest) = l.split_once('\t')?;
        let (path, agents) = rest.split_once('\t')?;
        Some((path.to_string(), (mark.parse().ok()?, agents.to_string())))
    };
    lines.filter_map(part).collect()
}

impl Kept {
    pub(super) fn open(home: &Path) -> Self {
        let mut name = DefaultHasher::new();
        home.hash(&mut name);
        let file = crate::config::dir().filter(|_| !cfg!(test)).map(|d| d.join(format!("chats-{:016x}.txt", name.finish())));
        Self::at(file)
    }

    fn at(file: Option<PathBuf>) -> Self {
        Kept { old: file.as_deref().map(lines).unwrap_or_default(), new: Vec::new(), file }
    }

    pub(super) fn load(&mut self, path: &Path) -> Option<Loaded> {
        let mark = mark(path);
        self.get(path, mark).or_else(|| super::watch::load(path, false).inspect(|found| self.put(path, mark, found)))
    }

    fn get(&mut self, path: &Path, mark: u64) -> Option<Loaded> {
        let (_, agents) = self.old.remove(path.to_str()?).filter(|o| o.0 == mark)?;
        serde_json::from_str(&agents).ok()
    }

    fn put(&mut self, path: &Path, mark: u64, found: &Loaded) {
        if let (Some(path), Ok(agents), true) = (path.to_str().filter(|p| !p.contains(['\t', '\n'])), serde_json::to_string(found), self.file.is_some()) {
            self.new.push((path.into(), mark, agents));
        }
    }

    pub(super) fn save(&mut self) {
        let gone = std::mem::take(&mut self.old).keys().any(|path| !Path::new(path).exists());
        let (Some(file), true) = (&self.file, gone || !self.new.is_empty()) else { return };
        let mut all = lines(file);
        all.retain(|path, _| Path::new(path).exists());
        all.extend(self.new.drain(..).map(|(path, mark, agents)| (path, (mark, agents))));
        let mut text = String::from(HEAD);
        for (path, (mark, agents)) in &all {
            text.extend(["\n", &mark.to_string(), "\t", path, "\t", agents]);
        }
        if let Err(e) = crate::config::write_whole(file, &text) {
            crate::crash::log(&format!("Could not keep the list of chats: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_read_once_comes_back_the_same_until_one_of_its_files_changes() {
        let dir = std::env::temp_dir().join(format!("nova-lean-{}", std::process::id()));
        let (path, subs) = (dir.join("projects").join("p").join("s1.jsonl"), dir.join("projects").join("p").join("s1").join("subagents"));
        fs::create_dir_all(&subs).unwrap();
        fs::write(&path, include_str!("fixtures/transcript.jsonl")).unwrap();
        let (file, now) = (dir.join("chats.txt"), mark(&path));
        let found = super::super::watch::load(&path, false).unwrap();
        let mut kept = Kept::at(Some(file.clone()));
        assert!(kept.get(&path, now).is_none());
        kept.put(&path, now, &found);
        kept.save();
        let back = Kept::at(Some(file.clone())).get(&path, now).unwrap();
        assert_eq!((format!("{:?}", back.0), &back.1), (format!("{:?}", found.0), &found.1));
        assert!(Kept::at(Some(file.clone())).get(&path, now + 1).is_none(), "a changed chat is read again");
        fs::write(subs.join("agent-x.meta.json"), "{}").unwrap();
        assert_ne!(mark(&path), now, "a new subagent counts as a change");
        fs::write(&file, "nova 0.0.1 chats 1\n1\tx\t[]").unwrap();
        assert!(Kept::at(Some(file.clone())).old.is_empty(), "another version reads everything again");
        fs::remove_file(&path).unwrap();
        fs::write(&file, format!("{HEAD}\n{now}\t{}\t[[],{{}}]", path.display())).unwrap();
        let mut kept = Kept::at(Some(file.clone()));
        kept.save();
        assert!(lines(&file).is_empty(), "a deleted chat leaves the file, also when nothing new was read");
        kept.put(&file, 1, &(Vec::new(), HashMap::new()));
        kept.save();
        assert_eq!(lines(&file).len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
