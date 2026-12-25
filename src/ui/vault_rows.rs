use super::*;
use crate::meaning::{self, State};

pub(super) const HEADING: &str = "Long-term notes";
const FOLDER: [&str; 2] = ["Notes folder", "A folder of Markdown files, such as an Obsidian vault. New and resumed chats can search and read it, and propose notes that you accept, edit or skip. What a chat reads goes to its provider"];
const ADD: [&str; 2] = ["Add a subfolder Nova never reads…", "Notes in it are not searched, read or written. Folders that start with a dot, such as .obsidian and .git, never are"];
const AUTO: [&str; 2] = ["Keep and update notes without asking", "Agents save new notes and changes by themselves, and a notice says so. Removing a note always asks"];
const MEANING: [&str; 2] = ["Search by meaning", "Finds notes that say the same in other words. It runs on this PC with a small English model from Hugging Face, a 31 MB download"];

#[derive(Clone, PartialEq)]
pub(super) enum Row {
    Folder,
    Never(PathBuf),
    Add,
    Auto,
    Meaning,
}

pub(super) fn words(row: &Row) -> String {
    match row {
        Row::Folder => format!("{} obsidian vault markdown long-term", FOLDER.join("\t")),
        Row::Never(f) => format!("Never read {}\tnotes folder", crate::privacy::place(f)),
        Row::Add => format!("{} exclude notes", ADD.join("\t")),
        Row::Auto => AUTO.join("\t"),
        Row::Meaning => format!("{} embedding model notes", MEANING.join("\t")),
    }
}

impl Shell {
    pub(super) fn vault_rows(&self) -> Vec<Row> {
        let on = !self.config.notes_places().is_empty();
        let more = self.config.notes_never.iter().cloned().map(Row::Never).chain([Row::Add, Row::Auto]);
        std::iter::once(Row::Folder).chain(more.filter(|_| on)).chain([Row::Meaning]).collect()
    }

    pub(super) fn notes_moved(&mut self) {
        self.config.save();
        crate::vault::lock(&self.vault).keep_only(&self.config.notes_places());
    }

    pub fn choose_notes(&mut self, project: Option<&Path>, dir: PathBuf) {
        let said = format!("New and resumed chats can search the notes in {}", crate::privacy::place(&dir));
        match project {
            None => self.config.notes_folder = Some(dir),
            Some(f) => self.config.projects.iter_mut().filter(|p| p.folder == f).for_each(|p| p.notes = Some(dir.clone())),
        }
        self.notes_moved();
        (self.notice_ok, self.notice) = (true, Some(said));
    }

    pub fn never_notes(&mut self, dir: PathBuf) {
        let inside = self.config.notes_places().iter().any(|p| dir != p.root && dir.starts_with(&p.root));
        (self.notice_ok, self.notice) = match inside {
            true => (true, Some(format!("Nova never reads {}", crate::privacy::place(&dir)))),
            false => (false, Some("Pick a folder inside the notes folder".into())),
        };
        if inside && !self.config.notes_never.contains(&dir) {
            self.config.notes_never.push(dir);
            self.notes_moved();
        }
    }

    pub(super) fn vault_row(&mut self, ui: &mut Ui, row: &Row, at: remote_rows::At) -> Option<Action> {
        let remote_rows::At { label, r, shown, view, picked, .. } = at;
        if ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let mut chips: Vec<(&str, &str)> = Vec::new();
        let (mut note, mut tone) = (String::new(), DIM);
        let (key, [name, mut tip]) = match row {
            Row::Folder => ("notes-folder".to_string(), FOLDER),
            Row::Never(f) => (format!("notes-never:{}", f.display()), ["Never read", "Notes in this folder are not searched, read or written"]),
            Row::Add => ("notes-never-add".into(), ADD),
            Row::Auto => ("notes-auto".into(), AUTO),
            Row::Meaning => ("notes-meaning".into(), MEANING),
        };
        match row {
            Row::Folder => match &self.config.notes_folder {
                Some(f) => {
                    note = crate::privacy::place(f);
                    chips = vec![("Change", "Pick another folder"), ("Remove", "Chats stop reading this folder; the notes stay as they are")];
                }
                None => chips = vec![("Choose", FOLDER[1])],
            },
            Row::Never(f) => {
                note = crate::privacy::place(f);
                chips = vec![("Remove", "Nova may read this folder again")];
            }
            Row::Meaning => match meaning::state() {
                State::Off => chips = vec![("Download", MEANING[1])],
                State::Getting(share) => {
                    ui.breathing = true;
                    note = format!("Downloading, {share}% of {} MB", meaning::MEGABYTES);
                    chips = vec![("Cancel", "Stops the download")];
                }
                State::On => {
                    note = "On".into();
                    chips = vec![("Remove", "Deletes the model; search matches words again")];
                }
                State::Failed(why) => {
                    (note, tone) = (why, RED);
                    chips = vec![("Try again", MEANING[1])];
                }
            },
            Row::Add | Row::Auto => {}
        }
        let mut right = label.x + label.w;
        let mut chosen = chips.first().map(|c| c.0);
        for (word, about) in chips.iter().rev() {
            let chip = word_chip(ui, word, right, r, view);
            ui.describe(format!("{key}-{}", word.to_lowercase().replace(' ', "-")), Role::Button, format!("{word}: {name}"), chip.intersect(&view));
            if ui.hovered(chip.intersect(&view)) {
                (tip, chosen) = (about, Some(*word));
            }
            right = chip.x - ui.px(S8);
        }
        if *row == Row::Auto {
            let track = switch_track(ui, label.x + label.w, r);
            if track.within(&view) {
                ui.switch(&format!("switch:{name}"), track, self.config.notes_auto, super::super::KEY);
            }
            right = track.x;
        }
        let x = label.x + row_name(ui, name, label, right, TEXT, view) + ui.px(S12);
        let small = ui.px(12.0);
        let fitted = ui.fit(&note, small, Font::Text, (right - x - ui.px(S8)).max(0.0));
        ui.text_in(&fitted, Rect { x, ..label }, small, tone, Font::Text, Some(view));
        let full = if fitted == note { tip.to_string() } else { format!("{note}\n{tip}") };
        ui.hint(shown, &full);
        let node = ui.access.len();
        ui.describe(key, if *row == Row::Auto { Role::CheckBox } else { Role::Button }, name, shown);
        ui.access[node].value = Some(match row {
            Row::Auto if self.config.notes_auto => "on".into(),
            Row::Auto => "off".into(),
            _ => note,
        });
        if !picked {
            return None;
        }
        match (row, chosen) {
            (Row::Folder, Some("Remove")) => {
                self.config.notes_folder = None;
                self.notes_moved();
                (self.notice_ok, self.notice) = (true, Some("Chats no longer read the notes folder; the notes stay as they are".into()));
            }
            (Row::Folder, _) => return Some(Action::NotesFolder(None)),
            (Row::Never(f), _) => {
                self.config.notes_never.retain(|n| n != f);
                self.notes_moved();
            }
            (Row::Add, _) => return Some(Action::NotesNever),
            (Row::Auto, _) => {
                self.config.notes_auto ^= true;
                self.config.save();
            }
            (Row::Meaning, Some("Cancel")) => meaning::cancel(),
            (Row::Meaning, Some("Remove")) => {
                (self.notice_ok, self.notice) = match meaning::remove() {
                    Ok(()) => (true, Some("Removed the search model; search matches words again".into())),
                    Err(e) => (false, Some(e)),
                }
            }
            (Row::Meaning, _) => meaning::download(),
        }
        None
    }
}
