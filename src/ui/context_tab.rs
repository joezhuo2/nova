use super::*;
use crate::context::{self, KINDS};
use crate::memory::{Entry, Group, Kind};

const RECOUNT: std::time::Duration = std::time::Duration::from_secs(3);

impl Shell {
    pub(super) fn context_tab(&mut self, ui: &mut Ui, p: &mut Panel, dir: &Path, area: Rect, focused: bool) {
        let kind = |path: &Path| KINDS.iter().map(|k| k.0).find(|k| context::file(dir, k) == path);
        if p.file.as_ref().is_some_and(|f| kind(&f.path).is_none()) {
            self.memory_show(ui, p, None);
        }
        let uses = context::recount(&self.context_counts, dir, RECOUNT);
        if let Some(f) = &mut p.file {
            f.rewrite = Some(context::by_human);
            let same = self.context_dressed.as_ref().is_some_and(|(path, had)| *path == f.path && uses.as_ref().is_some_and(|u| Arc::ptr_eq(u, had)));
            if let (false, Some(uses), Some(kind)) = (same, &uses, kind(&f.path)) {
                let own = uses.clone();
                f.dress(Some(Box::new(move |text| own.noted(kind, text))));
                self.context_dressed = Some((f.path.clone(), uses.clone()));
            }
        } else {
            self.context_dressed = None;
        }
        let files = KINDS.iter().map(|(kind, title)| {
            let path = context::file(dir, kind);
            Entry { exists: path.is_file(), path, name: title.to_string(), kind: Kind::Level }
        });
        let about = "A project's chats share facts, failures and blockers; your edits are saved as yours";
        let group = Group { title: "Task memory", about, files: files.collect(), new_in: None };
        let task = dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let place = uses.filter(|u| u.any()).map_or(format!("Task: {task}"), |u| format!("{} · {task}", u.total()));
        let keys = focused && p.file.as_ref().is_some_and(|f| f.focus);
        self.file_list(ui, p, area, keys, &place, Some(vec![group]));
    }
}
