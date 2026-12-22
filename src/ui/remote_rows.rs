use super::*;
use crate::config::REMOTE_SCOPES;

const DEFAULT: [&str; 2] = ["Remote control on by default", "New and resumed Claude chats can be continued from the Claude app or claude.ai/code at once. One chat's own switch (its ⋯ menu) still wins for that chat. Other providers do not have it"];
const SCOPE: [&str; 2] = ["Chats in", "Which folders turn Remote control on by themselves. A folder counts with everything in it and its git worktrees"];
const ADD: &str = "Add a folder to this list…";
const PICK: &str = "Choose another folder…";
const DISPATCH: &str = "Dispatch from phone";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    Default,
    Scope,
    Folder(usize),
    Add,
    Dispatch,
}

pub(super) struct At<'a> {
    pub i: usize,
    pub label: Rect,
    pub r: Rect,
    pub shown: Rect,
    pub view: Rect,
    pub busy: bool,
    pub picked: bool,
    pub anchored: &'a mut bool,
}

impl Shell {
    pub(super) fn remote_rows(&self) -> Vec<Row> {
        let c = &self.config;
        let listed = c.remote_default && c.remote_scope != "all";
        let folders = (0..c.remote_folders.len()).map(Row::Folder).chain([Row::Add]).filter(|_| listed);
        [Row::Default].into_iter().chain(c.remote_default.then_some(Row::Scope)).chain(folders).chain([Row::Dispatch]).collect()
    }

    pub(super) fn remote_words(&self, row: Row) -> String {
        match row {
            Row::Default => format!("{}\t{} phone", DEFAULT[0], DEFAULT[1]),
            Row::Scope => format!("Remote control: which folders\t{} {}", SCOPE[1], REMOTE_SCOPES.map(|s| s.0).join(" ")),
            Row::Folder(k) => format!("{}\tRemote control folder", self.config.remote_folders[k].display()),
            Row::Add => "Remote control: add a folder to the list\tproject".into(),
            Row::Dispatch => format!("{DISPATCH}\t{}", self.dispatch_words().1),
        }
    }

    pub(super) fn dispatch_words(&self) -> (String, String) {
        let d = crate::dispatch::lock(&self.dispatch).clone();
        let place = |f: Option<&Path>| f.and_then(crate::config::folder_name).unwrap_or("the bar's folder".into());
        let (here, key) = (place(d.folder.as_deref()), self.config.key("dispatch"));
        let (state, about) = match d.state() {
            "off" => ("Off".into(), format!("Start new agents in {} from the Claude app or claude.ai/code while Nova runs; they show up here", place(self.config.folder.as_deref()))),
            "on" => {
                let running = if d.running > 0 { format!(", {} running", d.running) } else { String::new() };
                (format!("On in {here}"), format!("Agents you start from the Claude app or {} run in {here} and show up here{running}. Turn it off", d.url.as_deref().unwrap_or("claude.ai/code")))
            }
            "failed" => {
                let why = d.failed.as_deref().unwrap_or_default().trim_end_matches('.').to_string();
                (format!("Failed in {here}: {why}"), format!("{why}. Nova tries again by itself; turn it off to stop"))
            }
            _ => (format!("Starting in {here}"), format!("Connecting to claude.ai for {here}")),
        };
        (state, if key.is_empty() { about } else { format!("{about} · {key}") })
    }

    pub(super) fn remote_offers(&self) -> Vec<PathBuf> {
        let c = &self.config;
        let mut out: Vec<PathBuf> = Vec::new();
        for f in c.projects.iter().flat_map(|p| std::iter::once(&p.folder).chain(&p.folders)).chain(&c.recent) {
            if !out.contains(f) && !c.remote_folders.contains(f) {
                out.push(f.clone());
            }
        }
        out
    }

    pub(super) fn remote_choices(&self, row: Row) -> Option<Vec<String>> {
        match row {
            Row::Scope => Some(REMOTE_SCOPES.map(|s| s.0.to_string()).to_vec()),
            Row::Add => Some(self.remote_offers().iter().map(|f| format!("{}\t{}", crate::config::folder_name(f).unwrap_or_else(|| f.display().to_string()), f.display())).chain([PICK.to_string()]).collect()),
            _ => None,
        }
    }

    pub(super) fn remote_choose(&mut self, row: Row, k: usize) -> Option<Action> {
        match row {
            Row::Scope => self.config.remote_scope = REMOTE_SCOPES[k].1.into(),
            _ => match self.remote_offers().get(k) {
                Some(f) => self.config.remote_folders.push(f.clone()),
                None => return Some(Action::AddRemoteFolder),
            },
        }
        self.config.save();
        None
    }

    pub(super) fn remote_row(&mut self, ui: &mut Ui, p: &mut Panel, row: Row, at: At) -> Option<Action> {
        let At { i, label, r, shown, view, busy, picked, anchored } = at;
        let (size, small, node) = (ui.px(14.0), ui.px(12.0), ui.access.len());
        if ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        match row {
            Row::Default | Row::Dispatch => {
                let on = if row == Row::Default { self.config.remote_default } else { self.config.dispatch.is_some() };
                let (name, said, tip) = if row == Row::Default {
                    (DEFAULT[0], String::new(), format!("{} · {}", DEFAULT[1], self.config.key("remote")))
                } else {
                    let (said, tip) = self.dispatch_words();
                    (DISPATCH, said, tip)
                };
                let w = ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                let (tw, th) = (ui.px(30.0), ui.px(16.0));
                let track = Rect::new(label.x + label.w - tw, r.y + ((r.h - th) * 0.5).round(), tw, th);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, on, super::super::KEY);
                }
                if !said.is_empty() {
                    let fitted = ui.fit(&said, small, Font::Text, (label.w - w - tw - ui.px(30.0)).max(0.0));
                    let sw = ui.measure(&fitted, small, Font::Text);
                    ui.text_in(&fitted, Rect { x: track.x - sw - ui.px(S12), ..label }, small, if said.starts_with("Failed") { RED } else { DIM }, Font::Text, Some(view));
                }
                ui.hint(shown, &tip);
                ui.describe(if row == Row::Default { "remote-default" } else { "dispatch" }, Role::CheckBox, if said.is_empty() { name.to_string() } else { format!("{name}, {said}") }, shown);
                ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                if picked && row == Row::Default {
                    self.config.remote_default ^= true;
                    self.config.save();
                } else if picked {
                    self.toggle_dispatch();
                }
            }
            Row::Scope => {
                let k = REMOTE_SCOPES.iter().position(|s| s.1 == self.config.remote_scope).unwrap_or(0);
                ui.text_in(SCOPE[0], label, size, TEXT, Font::Text, Some(view));
                let anchor = choice_chip(ui, REMOTE_SCOPES[k].0, label, r, view);
                if !busy {
                    ui.hint(shown, SCOPE[1]);
                }
                ui.describe("remote-scope", Role::ComboBox, SCOPE[1], shown);
                ui.access[node].value = Some(REMOTE_SCOPES[k].0.into());
                Self::remote_menu(p, i, anchor, k, picked && !busy, anchored);
            }
            Row::Folder(k) => {
                let folder = self.config.remote_folders.get(k).cloned()?;
                let path = folder.display().to_string();
                let fitted = ui.fit(&path, size, Font::Text, label.w - ui.px(24.0));
                ui.text_in(&fitted, label, size, TEXT, Font::Text, Some(view));
                let w = ui.measure(CROSS, small, Font::Icon);
                ui.text_in(CROSS, Rect { x: label.x + label.w - w, ..label }, small, DIM, Font::Icon, Some(view));
                ui.hint(shown, &if fitted == path { "Click to take this folder off the list".into() } else { format!("{path}. Click to take this folder off the list") });
                ui.describe(format!("remote-folder:{k}"), Role::Button, format!("Remove {path} from the Remote control list"), shown);
                if picked {
                    self.config.remote_folders.remove(k);
                    self.config.save();
                    self.removed(format!("Took {path} off the Remote control list"), Undo::RemoteFolder(k, folder));
                }
            }
            Row::Add => {
                ui.text_in(ADD, label, size, TEXT, Font::Text, Some(view));
                if !busy {
                    ui.hint(shown, if self.config.remote_folders.is_empty() && self.config.remote_scope == "only" { "No folder is listed yet, so no chat turns it on by itself" } else { "Your projects, recent folders, or any other folder" });
                }
                ui.describe("remote-add", Role::Button, ADD.trim_end_matches('…'), shown);
                if picked && !busy && self.remote_offers().is_empty() {
                    return Some(Action::AddRemoteFolder);
                }
                let anchor = Rect { w: ui.px(1.0), ..label };
                Self::remote_menu(p, i, anchor, 0, picked && !busy, anchored);
            }
        }
        if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i && picked && busy) {
            m.2.closing = true;
        }
        None
    }

    fn remote_menu(p: &mut Panel, i: usize, anchor: Rect, sel: usize, open: bool, anchored: &mut bool) {
        if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
            (m.1, *anchored) = (anchor, true);
        }
        if open {
            (p.menu, *anchored) = (Some((i, anchor, Menu { sel, right: anchor.w > 2.0, ..Menu::default() })), true);
        }
    }
}
