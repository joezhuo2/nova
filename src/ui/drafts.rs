use super::*;

impl Shell {
    pub fn load_drafts(&mut self, file: Option<PathBuf>) {
        if let Some(file) = &file {
            self.drafts_saved = draft::read(file);
            self.drafts.extend(self.drafts_saved.iter().cloned());
        }
        self.drafts_file = file;
    }

    pub(super) fn drafts_now(&self, ui: &Ui) -> Vec<(String, Draft)> {
        let closed = self.drafts.iter().filter_map(|(id, d)| draft::kept(id, d.clone()));
        let open = self.panels.iter().flat_map(Panel::all).filter_map(|p| p.draft_key().and_then(|id| draft::kept(&id, p.draft(ui))));
        let mut kept: Vec<(String, Draft)> = closed.chain(open).collect();
        for (id, q) in self.queued.iter().filter(|q| !q.1.trim().is_empty()) {
            let runs: Vec<String> = self.config.schedules.iter().filter(|s| s.queued && s.bound() == Some(id.as_str())).map(|s| s.text()).collect();
            let runs: Vec<&str> = runs.iter().map(String::as_str).collect();
            let text = crate::agents::relay::typed_only(q, &runs);
            if text.is_empty() {
                continue;
            }
            let mut held = Draft { text, ..Draft::default() };
            match kept.iter().position(|d| d.0 == *id) {
                Some(k) => {
                    held.join(std::mem::take(&mut kept[k].1));
                    kept[k].1 = held;
                }
                None => kept.extend(draft::kept(id, held)),
            }
        }
        let (lost, mut all): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(id, _)| self.unborn.contains_key(id));
        if !lost.is_empty() {
            let mut new = all.iter().position(|d| d.0.is_empty()).map(|i| all.remove(i).1).unwrap_or_default();
            lost.into_iter().for_each(|(_, d)| new.join(d));
            all.extend(draft::kept("", new));
        }
        all.iter_mut().for_each(|(_, d)| d.text = crate::agents::relay::real(&d.text));
        all
    }

    pub fn has_draft(&self, ui: &Ui, id: &str) -> bool {
        self.drafts.get(id).is_some_and(|d| !d.is_empty()) || self.panels.iter().flat_map(Panel::all).any(|p| p.aim.as_deref() == Some(id) && !p.draft(ui).is_empty())
    }

    pub fn hand_draft(&mut self, ui: &mut Ui, from: &str, to: &str) {
        let Some(d) = (from != to).then(|| self.drafts.remove(from)).flatten() else { return };
        match self.panels.iter_mut().find(|p| p.aim.as_deref() == Some(to)) {
            Some(p) => {
                let mut now = p.draft(ui);
                now.join(d);
                p.put(ui, now);
            }
            None => self.drafts.entry(to.into()).or_default().join(d),
        }
    }

    pub(super) fn keep_drafts(&mut self, ui: &Ui) {
        if self.drafts_file.is_none() || ui.time - self.drafts_checked < DRAFT_SECS || self.drafts_job.as_ref().is_some_and(|j| !j.is_finished()) {
            return;
        }
        self.drafts_checked = ui.time;
        let next = draft::merge(&self.drafts_saved, self.drafts_now(ui));
        if let Some(file) = self.drafts_file.clone().filter(|_| next != self.drafts_saved) {
            let list = next.clone();
            self.drafts_job = Some(std::thread::spawn(move || _ = draft::write(&file, &list)));
            self.drafts_saved = next;
        }
    }

    pub fn save_drafts(&mut self, ui: &Ui) {
        self.code.review.flush(ui, self.repos.demo.is_some());
        self.code.issue.flush(ui, self.repos.demo.is_some());
        self.sky_save(ui);
        lock(&self.lessons).flush();
        let panels = std::mem::take(&mut self.panels);
        for f in panels.iter().flat_map(Panel::all).flat_map(|p| p.file.iter().chain(&p.kept)) {
            self.vault_keep(ui, f);
        }
        self.panels = panels;
        let Some(file) = self.drafts_file.clone() else { return };
        if let Some(job) = self.drafts_job.take() {
            _ = job.join();
        }
        let next = draft::merge(&self.drafts_saved, self.drafts_now(ui));
        if next != self.drafts_saved {
            _ = draft::write(&file, &next);
            self.drafts_saved = next;
        }
    }

    pub fn set_draft(&mut self, ui: &mut Ui, id: String, text: &str) {
        let typed = crate::agents::relay::typed(text);
        let text = typed.as_deref().unwrap_or(text);
        let noted = self.noted.clone();
        let joined = |draft: Draft| if draft.text.trim() == text.trim() { draft } else { quote::before(text, draft, &noted) };
        let mine = |p: &Panel| p.aim.as_ref() == Some(&id);
        match self.panels.iter_mut().find_map(|p| if mine(p) { Some(p) } else { p.parked.iter_mut().find(|p| mine(p)) }) {
            Some(p) => {
                let draft = joined(p.draft(ui));
                p.put(ui, draft);
            }
            None => {
                let draft = joined(self.drafts.remove(&id).unwrap_or_default());
                self.drafts.insert(id, draft);
            }
        }
    }

    pub fn suggest(&mut self, ui: &mut Ui, id: &str, text: &str) {
        if let Some(p) = self.panels.iter().find(|p| p.aim.as_deref() == Some(id)).filter(|p| ui.inputs[p.input].text().trim().is_empty()) {
            ui.set_input(p.input, text);
        }
    }

    pub fn aim_at(&mut self, from: &str, to: &str) {
        self.panels.iter_mut().filter(|p| p.aim.as_deref() == Some(from)).for_each(|p| p.aim = Some(to.into()));
        self.grid.iter_mut().flatten().chain(&mut self.restore).filter(|id| *id == from).for_each(|id| *id = to.into());
    }

    pub fn unsown(&mut self) {
        self.sown = 0.0;
        self.grid.iter_mut().for_each(|c| c.retain(|id| id != FRESH));
        self.grid.retain(|c| !c.is_empty());
    }

    pub fn follow(&mut self, ui: &mut Ui, from: &str, to: &str) {
        if self.showing() == Some(from) {
            self.open_aimed(ui, to.into());
        } else {
            self.aim_at(from, to);
        }
    }
}
