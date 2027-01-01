use super::*;

impl Shell {
    pub(super) fn removed(&mut self, said: String, undo: Undo) {
        (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said.clone()), String::new());
        self.undo = Some((said, undo));
    }

    pub(super) fn take_back(&mut self, ui: &mut Ui) -> Option<Action> {
        let (_, undo) = self.undo.take()?;
        let c = &mut self.config;
        let said = match undo {
            Undo::Settings(path, before) => {
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                if let Err(e) = if self.repos.demo.is_some() { Ok(()) } else { crate::agents::settings::save(&path, &before) } {
                    (self.notice_ok, self.notice) = (false, Some(e));
                    return None;
                }
                for p in self.panels.iter_mut().filter(|p| p.doc.as_ref().is_some_and(|d| d.0 == path)) {
                    p.doc = Some((path.clone(), Ok(before.clone()), ui.time));
                }
                format!("Put back {name}")
            }
            Undo::Schedule(i, s) => {
                c.schedules.insert(i.min(c.schedules.len()), s);
                "Put back the schedule".into()
            }
            Undo::Folder(i, d) => {
                c.add_dirs.insert(i.min(c.add_dirs.len()), d);
                "Put back the extra folder".into()
            }
            Undo::RemoteFolder(i, d) => {
                c.remote_folders.insert(i.min(c.remote_folders.len()), d);
                "Put back the folder on the Remote control list".into()
            }
            Undo::Remote(i, h) => {
                c.remotes.insert(i.min(c.remotes.len()), h);
                crate::remote::set_hosts(&c.remotes);
                "Put back the remote".into()
            }
            Undo::Connector(name, scope, config, folder) => {
                let args = ["mcp".into(), "add-json".into(), "--scope".into(), scope, name.clone(), config.to_string()];
                self.mcp_cli(&name, args.to_vec(), "Putting back…", format!("Put back {name}"), folder);
                return None;
            }
            Undo::Turn(key) => return self.redo_turn(&key),
            Undo::Project(i, p) => {
                c.projects.insert(i.min(c.projects.len()), p);
                "Put back the project".into()
            }
            Undo::Design(folder, old) => {
                self.design_restore(ui, &folder, *old);
                "Put back the project's design system".into()
            }
            Undo::Workflow(i, r) => {
                c.workflows.insert(i.min(c.workflows.len()), r);
                "Put back the rule".into()
            }
            Undo::Rule(i, r) => {
                self.rules.insert(i.min(self.rules.len()), r);
                crate::rules::save(&self.rules);
                "Put back the rule".into()
            }
            Undo::Lesson(l) => self.lesson_back(*l),
        };
        self.config.save();
        (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said), String::new());
        None
    }

    pub(super) fn redo_turn(&mut self, key: &str) -> Option<Action> {
        if self.undoing.is_some() {
            return self.still_undoing();
        }
        let (_, id, folder, turns, saved, paths) = self.turned.remove(self.turned.iter().position(|t| t.0 == key)?);
        self.undo = None;
        if self.repos.demo.is_some() {
            let said = crate::agents::undo::back_said(paths.len(), 0);
            return Some(self.undone(id, folder, turns, true, (saved, paths, said)));
        }
        self.write_turn(id, folder, turns, true, move || {
            let (done, said) = crate::agents::undo::put_back(&saved);
            (saved, done, said)
        })
    }

    pub(super) fn still_undoing(&mut self) -> Option<Action> {
        (self.notice_ok, self.notice) = (false, Some("Still writing the last turn's files".into()));
        None
    }

    pub(super) fn write_turn(&mut self, id: String, folder: PathBuf, turns: Vec<String>, back: bool, write: impl FnOnce() -> Undone + Send + 'static) -> Option<Action> {
        let Some(name) = crate::remote::name(&folder).map(|n| privacy::server(&n).into_owned()) else {
            let done = write();
            return Some(self.undone(id, folder, turns, back, done));
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || _ = tx.send(write()));
        self.undoing = Some((id, folder, turns, back, rx));
        (self.notice_ok, self.notice) = (true, Some(format!("Writing this turn's files on {name}…")));
        None
    }

    pub(super) fn undo_done(&mut self) -> Option<Action> {
        let done = self.undoing.as_ref()?.4.try_recv().ok()?;
        let (id, folder, turns, back, _) = self.undoing.take()?;
        Some(self.undone(id, folder, turns, back, done))
    }

    pub(super) fn undone(&mut self, id: String, folder: PathBuf, turns: Vec<String>, back: bool, (saved, done, said): Undone) -> Action {
        self.disk_changed(&id, &folder);
        (self.notice_ok, self.notice, self.notice_at.0) = (!done.is_empty(), Some(said.clone()), String::new());
        if !back && !done.is_empty() {
            let key = format!("{id}:{}", turns[0]);
            self.turned.retain(|t| t.0 != key);
            self.turned.push((key.clone(), id.clone(), folder, turns.clone(), saved, done.clone()));
            self.turned.drain(..self.turned.len().saturating_sub(TURNED));
            self.undo = Some((said, Undo::Turn(key)));
        }
        Action::Undone(id, turns, done, back)
    }

    pub(super) fn disk_changed(&mut self, id: &str, folder: &Path) {
        for p in self.panels.iter_mut().filter(|p| p.aim.as_deref() == Some(id)) {
            self.git_diffs.forget(&(folder.to_path_buf(), p.diff_source.clone()));
            (p.texts, p.unfolded) = Default::default();
        }
    }

    pub(super) fn undo_turn(&mut self, id: &str, folder: PathBuf, p: &crate::agents::undo::Plan) -> Option<Action> {
        if self.undoing.is_some() {
            return self.still_undoing();
        }
        if self.repos.demo.is_some() {
            let (done, said) = crate::agents::undo::pretend(p);
            return Some(self.undone(id.into(), folder, p.turns.clone(), false, (Default::default(), done, said)));
        }
        let plan = p.clone();
        self.write_turn(id.into(), folder, p.turns.clone(), false, move || crate::agents::undo::apply(&plan))
    }

    pub(super) fn turn_plan(&mut self, a: &Agent, at: &str) -> Option<crate::agents::undo::Plan> {
        let last = a.messages.iter().rev().find(|m| m.user && m.id.is_some()).and_then(|m| m.id.as_deref());
        let locked = crate::remote::host(&a.folder).is_some_and(|h| h.password && !crate::remote::has_password(h.remote.target()));
        if locked || crate::agents::acp::provider(&a.model).is_some() || (a.busy() && last == Some(at)) {
            return None;
        }
        match self.repos.demo {
            Some(_) => crate::agents::demo::undo_plan(a, at),
            None => {
                let ((tx, rx), roots, id, turn, folder) = (std::sync::mpsc::channel(), self.roots.clone(), a.id.clone(), at.to_string(), a.folder.clone());
                std::thread::spawn(move || _ = tx.send(crate::agents::undo::plan(&roots, &id, &turn, &folder)));
                self.planning = Some((a.id.clone(), at.into(), rx));
                None
            }
        }
    }
}
