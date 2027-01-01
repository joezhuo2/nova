use crate::*;

impl State {
    pub(crate) fn carry_dirs(&mut self, id: &str) {
        let Some(dirs) = self.store.get(id).map(|a| a.dirs.clone()).filter(|d| !d.is_empty()) else { return };
        if let Some(d) = self.drivers.iter_mut().find(|d| d.id == id) {
            _ = d.ask(agents::dirs::request(&dirs));
        }
        self.dirs.insert(id.into(), dirs);
        if !self.demo {
            agents::dirs::save(&self.dirs);
        }
    }

    pub(crate) fn set_dirs(&mut self, id: &str, dirs: Vec<PathBuf>) {
        let Some(a) = self.store.agents.iter().find(|a| a.id == id) else { return };
        let said = match (dirs.iter().find(|d| !a.dirs.contains(d)), a.dirs.iter().find(|d| !dirs.contains(d))) {
            (Some(d), _) => format!("Added {}", agents::dirs::shown(d)),
            (_, Some(d)) => format!("Removed {}", agents::dirs::shown(d)),
            _ => return,
        };
        let before = a.dirs.iter().map(|d| d.to_string_lossy()).collect::<Vec<_>>().join("
");
        let live = match self.drivers.iter_mut().find(|d| d.id == id).map(|d| d.ask(agents::dirs::request(&dirs))) {
            Some(Ok(request)) => self.asked.insert((id.into(), request), (id.into(), "dirs".into(), before)).is_none(),
            Some(Err(e)) => return (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("Could not change the chat's folders: {e}"))),
            None => false,
        };
        self.keep_dirs(id, dirs);
        (self.shell.notice_ok, self.shell.notice) = (true, Some(if live { said } else { format!("{said} for when this chat runs again") }));
    }

    pub(crate) fn add_dir(&mut self, id: Option<&str>, dir: PathBuf) {
        let shown = agents::dirs::shown(&dir);
        let Some(id) = id else {
            let place = remote::name(&dir).map_or(String::new(), |n| format!(" on {}", privacy::server(&n)));
            if !self.shell.config.add_dirs.contains(&dir) {
                self.shell.config.add_dirs.push(dir);
                self.shell.config.save();
            }
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("New agents{place} can use {shown}")));
        };
        let Some(mut dirs) = self.store.get(id).map(|a| a.dirs.clone()) else { return };
        if dirs.contains(&dir) {
            return (self.shell.notice_ok, self.shell.notice) = (true, Some(format!("This chat already has {shown}")));
        }
        dirs.push(dir);
        self.set_dirs(id, dirs);
    }

    pub(crate) fn find_dir(&mut self, id: Option<String>, folder: PathBuf, args: &str) {
        let name = remote::name(&folder).unwrap_or_default();
        let (ok, said) = match agents::dirs::resolve_far(args, &folder) {
            _ if args.is_empty() => {
                if let Some(id) = &id {
                    self.shell.suggest(&mut self.ui, id, "/add-dir ");
                }
                (true, format!("Type the folder on {name} after /add-dir, such as /add-dir ~/code"))
            }
            _ if self.demo => (true, format!("The demo looks for nothing on {name}")),
            Err(e) => (false, e),
            Ok(wanted) => {
                let (tx, proxy, said) = (self.found_dirs.0.clone(), self.proxy.clone(), format!("Looking for {wanted} on {name}…"));
                std::thread::spawn(move || {
                    _ = tx.send((id, remote::folder(&folder, &wanted)));
                    _ = proxy.send_event(UserEvent::Lines);
                });
                (true, said)
            }
        };
        (self.shell.notice_ok, self.shell.notice) = (ok, Some(said));
    }

    pub(crate) fn keep_dirs(&mut self, id: &str, dirs: Vec<PathBuf>) {
        if let Some(a) = self.store.agents.iter_mut().find(|a| a.id == id) {
            a.dirs.clone_from(&dirs);
        }
        if dirs.is_empty() {
            self.dirs.remove(id);
        } else {
            self.dirs.insert(id.into(), dirs);
        }
        if !self.demo {
            agents::dirs::save(&self.dirs);
        }
    }
}
