use super::*;
use crate::context::{self, KINDS};
use crate::memory::{Entry, Group, Kind};

impl Shell {
    pub(super) fn context_tab(&mut self, ui: &mut Ui, p: &mut Panel, dir: &Path, area: Rect, focused: bool) {
        if p.file.as_ref().is_some_and(|f| !KINDS.iter().any(|k| context::file(dir, k.0) == f.path)) {
            self.memory_show(ui, p, None);
        }
        if let Some(f) = &mut p.file {
            f.rewrite = Some(context::by_human);
        }
        let files = KINDS.iter().map(|(kind, title)| {
            let path = context::file(dir, kind);
            Entry { exists: path.is_file(), path, name: title.to_string(), kind: Kind::Level }
        });
        let about = "Facts, failures and blockers are shared by a project's chats; your edits are saved as yours";
        let group = Group { title: "Task memory", about, files: files.collect(), new_in: None };
        let place = format!("Task: {}", dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
        let keys = focused && p.file.as_ref().is_some_and(|f| f.focus);
        self.file_list(ui, p, area, keys, &place, Some(vec![group]));
    }
}
