use super::*;
use crate::agents::git::Pr;
use crate::config::{Project, Thread};
use crate::team::{Stand, stand};

pub(super) const PROJECTS: &str = "\u{E838}";
const TABS: [&str; 6] = ["Instructions", "Pinned files", "Memory", "Settings", "Design", "Threads"];
const TIPS: [&str; 6] = [
    "The folder's CLAUDE.md, which Claude reads at the start of every chat there",
    "Files sent as @ mentions with the first message of each new chat in the folder",
    "Every memory file Claude loads in this folder: read, edit, create and delete them here",
    "The model, effort and permission mode new chats here start with, and the project's folders",
    "The fonts, colours, spacing and components agents use when they design something here",
    "The coordinator, its task list, the threads it started by status, and other chats in the folder",
];
const DESIGN: usize = 4;
const THREADS: usize = 5;
const GROUPS: [&str; 6] = ["Ready for review", "Waiting on you", "Working", "Landing", "Idle", "Resolved"];
const DEFAULTS: [&str; 5] = ["Model", "Effort", "Permission mode", "Daily budget", "Monthly budget"];
const DOLLARS: &Choices = &[("$1", "1"), ("$2", "2"), ("$5", "5"), ("$10", "10"), ("$20", "20"), ("$50", "50"), ("$100", "100"), ("$200", "200"), ("$500", "500"), ("$1,000", "1000")];
const DONE_SHOWN: usize = 3;
const UNSET: &str = "Bar's choice";

fn unset(c: usize) -> &'static str {
    if c < 3 { UNSET } else { "No limit" }
}

#[derive(Clone)]
enum Do {
    Open(usize),
    Remove(usize),
    Forget(usize),
    Keep,
    New,
    Name,
    Parent,
    Add,
    Back,
    Create(PathBuf),
    Pin,
    Unpin(usize),
    File(PathBuf),
    Shut,
    Pick(usize),
    Session(String),
    Load(String),
    Coordinate,
    Pause,
    Resolve(String, bool),
    Folder,
    Unfolder(usize),
    Notes,
    NoNotes,
}

fn icon(act: &Do) -> Option<&'static str> {
    match act {
        Do::New | Do::Add | Do::Folder => Some(rules_card::ADD),
        Do::Name | Do::Forget(_) => Some(CHECK),
        Do::Parent => Some(FOLDER_ICON),
        Do::Remove(_) | Do::Unfolder(_) | Do::Keep => Some(CROSS),
        _ => None,
    }
}

fn group(t: &Thread, chat: Option<(Status, bool)>, pr: Option<&Pr>, merging: bool) -> usize {
    match (chat, pr.filter(|p| p.open && !p.draft)) {
        _ if t.resolved => 5,
        (Some((Status::NeedsPermission | Status::Error, _) | (_, true)), _) => 1,
        (Some((Status::Working, _)), _) => 2,
        (_, Some(_)) if merging => 3,
        (_, Some(_)) => 0,
        _ => 4,
    }
}

#[derive(Default)]
struct Row {
    key: String,
    text: String,
    side: String,
    tone: [u8; 4],
    tip: String,
    click: Option<Do>,
    chips: Vec<(&'static str, Do, &'static str)>,
    choice: Option<String>,
    field: bool,
    on: bool,
}

fn line(key: impl Into<String>, text: impl Into<String>, tone: [u8; 4]) -> Row {
    Row { key: key.into(), text: text.into(), tone, ..Row::default() }
}

pub fn not_claude(provider: &str) -> String {
    format!("A coordinator runs on Claude, not {provider}")
}

pub fn promoted(project: &str, was: Option<&str>, made: bool, wait: bool) -> String {
    let (first, what) = if made { (format!("Made the project {project} for this chat's folder. "), "it") } else { (String::new(), project) };
    let when = if wait { "once this turn and its background tasks end" } else { "now" };
    let took = was.map_or(String::new(), |w| format!(", and takes over the threads of {w}, which stays in the session list"));
    format!("{first}This chat coordinates {what} {when}{took}")
}

impl Shell {
    pub fn can_lead(&self, store: &Store, a: &Agent) -> bool {
        a.parent.is_none() && a.cloud.is_none() && !a.folder.as_os_str().is_empty() && crate::remote::split(&a.folder).is_none() && !store.called.contains_key(&a.id) && self.config.project_of(&a.id).is_none()
    }

    pub fn toggle_projects(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.projects && self.open) {
            return (p.closing, self.open) = (true, false);
        }
        self.focus_on(ui, "", Panel { projects: true, ..Panel::default() });
    }

    pub(super) fn new_coordinator(&mut self, v: &View) -> Option<Action> {
        let top = self.panels.last().filter(|p| self.open && !p.closing);
        let chat = top.and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
        let folder = match (top.filter(|p| p.projects).and_then(|p| p.folder.clone()), chat) {
            (Some(f), _) => Some(f),
            (None, Some(a)) => Some(self.config.project_of(&a.id).map_or(a.home.clone(), |p| p.folder.clone())),
            (None, None) => self.config.folder.clone(),
        };
        let project = folder.and_then(|f| self.config.projects.iter().find(|p| p.folder == f || p.folders.contains(&f)));
        if project.is_none() {
            (self.notice_ok, self.notice) = (false, Some("A coordinator works in a project: pick a project's folder on the bar, or add one in More > Code > Projects".into()));
        }
        project.map(|p| Action::Coordinate(p.folder.clone()))
    }

    pub fn add_project(&mut self, folder: PathBuf) {
        let name = folder.file_name().map_or(folder.display().to_string(), |n| n.to_string_lossy().into_owned());
        if self.config.projects.iter().any(|p| p.folder == folder) {
            return (self.notice_ok, self.notice) = (false, Some(format!("{} is already a project", crate::privacy::project(&name))));
        }
        self.config.projects.push(Project { name: name.clone(), folder, ..Project::default() });
        self.config.save();
        (self.notice_ok, self.notice) = (true, Some(format!("Added the project {}", crate::privacy::project(&name))));
    }

    pub fn add_project_folder(&mut self, folder: &Path, dir: PathBuf) {
        let Some(p) = self.config.projects.iter_mut().find(|p| p.folder == folder) else { return };
        let machine = |f: &Path| crate::remote::split(f).map(|s| s.0);
        let said = if machine(folder) != machine(&dir) {
            (false, format!("{} is not on the machine {} runs on", crate::privacy::place(&dir), crate::privacy::project(&p.name)))
        } else if p.folder == dir || p.folders.contains(&dir) {
            (false, format!("{} is already in {}", crate::privacy::place(&dir), crate::privacy::project(&p.name)))
        } else {
            p.folders.push(dir.clone());
            (true, format!("Added {}: new chats in {} can read and edit it", crate::privacy::place(&dir), crate::privacy::project(&p.name)))
        };
        self.config.save();
        (self.notice_ok, self.notice) = (said.0, Some(said.1));
    }

    fn thread_rows(&mut self, ui: &mut Ui, v: &View, pr: &Project) -> Vec<Row> {
        let mut rows = Vec::new();
        let status = |id: &str| v.store.get(id).map(|a| (a.status, v.store.agents.iter().any(|s| s.parent.as_deref() == Some(id) && s.status == Status::NeedsPermission)));
        if pr.coordinator.is_empty() {
            let chips = vec![("Start", Do::Coordinate, "Opens a chat that splits what you ask into threads, and posts an update when one finishes, fails or needs you")];
            rows.push(Row { chips, ..line("project-coordinator", "No coordinator yet: it splits work into threads and keeps you updated", DIM) });
        } else {
            let side = match status(&pr.coordinator) {
                _ if pr.paused => "Paused",
                Some((s, _)) => s.label(),
                None => "Idle",
            };
            let pause = if pr.paused { ("Resume", Do::Pause, "Lets the coordinator, its threads and the project's schedules run again") } else { ("Pause", Do::Pause, "Stops the coordinator and its threads, and holds new threads, schedules and messages until you resume") };
            let new = ("New", Do::Coordinate, "Starts a fresh coordinator that takes over these threads; the old chat stays in the session list");
            rows.push(Row { side: side.into(), tip: "Opens the coordinator: tell it what you want done".into(), click: Some(Do::Load(pr.coordinator.clone())), chips: vec![pause, new], ..line("project-coordinator", "Coordinator", TEXT) });
        }
        if !pr.coordinator.is_empty() {
            rows.extend(self.task_rows(pr));
        }
        let mut groups: [Vec<Row>; GROUPS.len()] = Default::default();
        for t in pr.threads.iter().rev() {
            let chat = v.store.get(&t.id);
            let pull = chat.filter(|_| !t.resolved).and_then(|a| self.repos.get(&a.folder)).and_then(|r| r.pr.filter(|p| p.open && p.head == r.branch));
            let merging = self.pilot.chats.get(&t.id).is_some_and(|c| c.merge);
            let k = group(t, status(&t.id), pull.as_ref(), merging);
            let side = [self.team.live(&t.id).map(|l| l.note()), chat.map(|a| model_label(&a.model)), pull.map(|p| format!("PR #{}", p.number))].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let chip = if t.resolved { ("Reopen", Do::Resolve(t.id.clone(), false), "Moves the thread back to Idle") } else { ("Resolve", Do::Resolve(t.id.clone(), true), "Marks the thread as done and ends its process; a message opens it again") };
            groups[k].push(Row { side, tip: "Opens the thread".into(), click: Some(Do::Load(t.id.clone())), chips: vec![chip], ..line(format!("project-thread:{}", t.id), crate::privacy::chat(&t.id, &t.title), TEXT) });
        }
        for (name, list) in GROUPS.iter().zip(groups).filter(|g| !g.1.is_empty()) {
            rows.push(line(format!("project-group:{name}"), ui.counted(&format!("project:{}:{name}", pr.folder.display()), [list.len() as f64], |[n]| format!("{name} ({n})")), DIM));
            rows.extend(list);
        }
        let chats: Vec<&Agent> = crate::ui::sessions::listed(v.store, "", 0, std::time::SystemTime::now()).into_iter().filter(|a| a.home == pr.folder && !pr.has(&a.id)).collect();
        if !chats.is_empty() {
            rows.push(line("project-chats", ui.counted(&format!("project:{}:chats", pr.folder.display()), [chats.len() as f64], |[n]| format!("Other chats ({n})")), DIM));
        }
        for a in &chats {
            let side = [a.status.label().to_string(), model_label(&a.model)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            rows.push(Row { side, tip: "Opens the chat".into(), click: Some(Do::Session(a.id.clone())), ..line(format!("project-chat:{}", a.id), crate::privacy::chat(&a.id, a.title.lines().next().unwrap_or_default()), TEXT) });
        }
        rows
    }

    fn task_rows(&self, pr: &Project) -> Vec<Row> {
        let all = self.team.of(&pr.folder);
        if all.is_empty() {
            return vec![line("project-tasks", "Tasks", DIM), line("project-tasks-none", "No tasks yet: the coordinator lists its plan here", DIM)];
        }
        let mut rows: Vec<(usize, Row)> = all.iter().map(|t| {
            let thread = pr.threads.iter().find(|x| x.id == t.thread);
            let (rank, side) = match stand(t, all) {
                Stand::Running => (0, "In progress".to_string()),
                Stand::Ready => (1, "Ready".into()),
                Stand::Waiting(on) => (2, format!("Waits for {}", on.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(", "))),
                Stand::Done => (3, "Done".into()),
            };
            let name = format!("#{} {}", t.id, crate::privacy::shown(&t.name));
            let tip = match thread {
                Some(x) => format!("{name}\nOpens its thread, {}", crate::privacy::chat(&x.id, &x.title)),
                None => String::new(),
            };
            let click = thread.map(|x| Do::Load(x.id.clone()));
            (rank, Row { side, tip, click, ..line(format!("project-task:{}", t.id), name, if rank == 3 { DIM } else { TEXT }) })
        }).collect();
        rows.sort_by_key(|r| r.0);
        let open = rows.iter().filter(|r| r.0 < 3).count();
        let older = rows.len().saturating_sub(open + DONE_SHOWN);
        rows.drain(open..open + older);
        let more = (older > 0).then(|| line("project-tasks-older", format!("{older} more done"), DIM));
        std::iter::once(line("project-tasks", format!("Tasks ({open} open)"), DIM)).chain(rows.into_iter().map(|r| r.1)).chain(more).collect()
    }

    pub fn pin_file(&mut self, folder: &Path, file: PathBuf) {
        if let Some(p) = self.config.projects.iter_mut().find(|p| p.folder == folder) {
            if !p.pinned.contains(&file) {
                p.pinned.push(file);
            }
            self.config.save();
        }
    }

    fn project_file(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<bool> {
        let f = p.file.as_mut()?;
        let home = std::env::home_dir().unwrap_or_default();
        let title = f.path.strip_prefix(&home).map_or(crate::privacy::place(&f.path), |r| crate::privacy::place(&Path::new("~").join(r)));
        match f.draw(ui, area, &title, focused, self.config.key("save"), self.config.vim, self.repos.demo.is_some()) {
            Some(editor::Event::Close) => return Some(true),
            Some(editor::Event::Notice(ok, said)) => {
                let path = f.path.clone();
                self.nova_saved(&path, ok, said);
            }
            None => {}
        }
        Some(false)
    }

    pub(super) fn projects_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        let (size, small, row, tab_h) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(ROW_LIST + S8));
        let demo = self.repos.demo.is_some();
        let open = p.folder.as_ref().and_then(|f| self.config.projects.iter().position(|x| x.folder == *f));
        if open.is_none() && p.folder.take().is_some() {
            self.memory_show(ui, p, None);
        }
        let (mut did, mut view, mut rows) = (None, area, Vec::new());
        let reading = matches!(p.tab, 1 | 2) && (p.file.as_ref().is_some_and(|f| f.focus && !f.locked) || p.adding.is_some());
        let mut viewing = false;
        if p.tab != DESIGN || open.is_none() {
            p.stop_typing(ui);
        }
        let picking = self.picker.as_ref().is_some_and(|k| !k.closing);
        if let Some(i) = open {
            let pr = self.config.projects[i].clone();
            let free = focused && p.adding.is_none() && p.typing.is_none() && !picking && p.menu.is_none() && p.file.as_ref().is_none_or(|f| !f.focus);
            let step = free.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.tab, s, TABS.len()));
            let mut tabs = TABS;
            let names = TABS.iter().map(|t| ui.measure(t, size, Font::Text) + ui.px(10.0)).sum::<f32>();
            if names > area.w {
                tabs[1] = "Files";
            }
            let back_w = ui.measure("All projects", small, Font::Text) + ui.px(28.0);
            let bar = match names + back_w > area.w {
                true => Rect { y: area.y + tab_h, ..area },
                false => Rect { w: area.w - back_w, ..area },
            };
            if let Some(t) = pills(ui, &tabs, p.tab, p.tab_pos, bar, "project-tab", &TIPS.map(String::from)).or(step) {
                if p.tab == 1 && p.file.as_ref().is_some_and(|f| pr.pinned.contains(&f.path)) {
                    self.memory_show(ui, p, None);
                }
                (p.tab, p.row, p.scroll, p.menu, p.adding) = (t, None, Scroll::default(), None, None);
            }
            let back = word_chip(ui, "All projects", area.x + area.w, Rect { y: area.y - ui.px(S4), h: ui.px(36.0), ..area }, area);
            ui.hint(back, &format!("Back to the list (Esc). This project is {}", crate::privacy::place(&pr.folder)));
            ui.describe("project-back", Role::Button, "All projects", back);
            if ui.clicked(back) {
                did = Some(Do::Back);
            }
            view = Rect { y: bar.y + tab_h, h: (area.y + area.h - bar.y - tab_h).max(0.0), ..area };
            match p.tab {
                0 => {
                    let nova = |d: &Path| Some(d.join(crate::instructions::FILE)).filter(|f| self.config.unified_instructions && f.is_file());
                    let path = crate::memory::roots(&[], Some(&pr.folder), demo).and_then(|r| r.project).map(|d| nova(&d).unwrap_or_else(|| d.join("CLAUDE.md")));
                    if p.file.as_ref().map(|f| &f.path) != path.as_ref() && path.as_ref().is_some_and(|f| f.is_file()) {
                        self.memory_show(ui, p, path.clone().map(|f| (f, false)));
                    }
                    match self.project_file(ui, p, view, focused) {
                        Some(true) => did = Some(Do::Back),
                        Some(false) => {}
                        None => {
                            let chips = path.into_iter().map(|f| ("Create", Do::Create(f), "Makes an empty CLAUDE.md in the project's folder")).collect();
                            rows.push(Row { chips, ..line("project-instructions", "No CLAUDE.md yet: Claude reads it at the start of every chat in this folder", DIM) });
                        }
                    }
                }
                1 => {
                    viewing = p.file.as_ref().is_some_and(|f| pr.pinned.contains(&f.path));
                    if viewing {
                        let list_w = if view.w < ui.px(500.0) { 0.0 } else { (view.w * 0.36).clamp(ui.px(220.0), ui.px(300.0)) };
                        let gap = if list_w > 0.0 { ui.px(S8 + S32) } else { 0.0 };
                        if self.project_file(ui, p, Rect { x: view.x + list_w + gap, w: view.w - list_w - gap, ..view }, focused) == Some(true) {
                            did = Some(Do::Shut);
                        }
                        view.w = list_w;
                    }
                    for (k, f) in pr.pinned.iter().enumerate() {
                        let name = f.file_name().map_or(f.display().to_string(), |n| n.to_string_lossy().into_owned());
                        let dir = f.parent().map(|d| d.strip_prefix(&pr.folder).unwrap_or(d).display().to_string()).unwrap_or_default();
                        let chips = vec![("Unpin", Do::Unpin(k), "Stops sending it with new chats; the file stays")];
                        let on = viewing && p.file.as_ref().is_some_and(|v| v.path == *f);
                        rows.push(Row { side: if viewing { String::new() } else { dir }, tip: format!("Read or edit {}", crate::privacy::place(f)), click: Some(Do::File(f.clone())), chips, on, ..line(format!("project-pin:{k}"), name, TEXT) });
                    }
                    if pr.pinned.is_empty() {
                        rows.push(line("project-pins-none", "No pinned files yet", DIM));
                    }
                    rows.push(Row { chips: vec![("Pin", Do::Pin, "Pick a file to send with the first message of each new chat here")], ..line("project-pin-add", "Pin a file…", TEXT) });
                    rows.push(line("project-pins-note", "New chats in this folder start with each pinned file as an @ mention", DIM));
                }
                2 => {
                    let roots = self.memory_roots(Some(&pr.folder));
                    if let Some(r) = roots.filter(|r| crate::memory::lock(&self.memory).want.as_ref() != Some(r)) {
                        crate::memory::refresh(&self.memory, r);
                    }
                    self.memory_card(ui, p, view, focused);
                }
                3 => {
                    for (c, (name, list)) in DEFAULTS.iter().zip([models(), EFFORTS, MODES, DOLLARS, DOLLARS]).enumerate() {
                        let id = [&pr.model, &pr.effort, &pr.mode, &pr.budget[0], &pr.budget[1]][c];
                        let value = if id.is_empty() { unset(c).to_string() } else { label(list, id) };
                        rows.push(Row { choice: Some(value), click: Some(Do::Pick(c)), ..line(format!("project-default:{c}"), *name, TEXT) });
                    }
                    rows.push(line("project-defaults-note", "Opening the project sets these on the bar; Bar's choice leaves the bar's as it is", DIM));
                    rows.push(line("project-budget-note", "At a budget, chats here stop taking messages. Spend is estimated at API prices from this PC's chats", DIM));
                    rows.push(Row { side: "main folder".into(), ..line("project-folder", crate::privacy::place(&pr.folder), TEXT) });
                    for (k, f) in pr.folders.iter().enumerate() {
                        let chips = vec![("Remove", Do::Unfolder(k), "Takes the folder out of the project; its files stay")];
                        rows.push(Row { chips, ..line(format!("project-folder:{k}"), crate::privacy::place(f), TEXT) });
                    }
                    let chips = vec![("Add", Do::Folder, "Pick another folder that new chats in this project can read and edit")];
                    rows.push(Row { chips, ..line("project-folder-add", "Add a folder to this project…", TEXT) });
                    let (text, chips) = match &pr.notes {
                        Some(f) => (format!("Long-term notes: {}", crate::privacy::place(f)), vec![("Change", Do::Notes, "Pick another folder of Markdown notes for this project"), ("Remove", Do::NoNotes, "This project uses the notes folder from Settings again; the notes stay")]),
                        None => ("Long-term notes: the folder from Settings".to_string(), vec![("Choose", Do::Notes, "Pick a folder of Markdown notes only this project's chats search and read")]),
                    };
                    rows.push(Row { chips, ..line("project-notes", text, TEXT) });
                }
                DESIGN => self.project_design(ui, p, i, view, focused),
                _ => rows = self.thread_rows(ui, v, &pr),
            }
        } else {
            for (i, pr) in self.config.projects.iter().enumerate() {
                let asked = format!("project:{}", pr.folder.display());
                if self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS) {
                    let chips = vec![("Remove", Do::Forget(i), "Forgets the project in Nova; its folder and files stay"), ("Keep", Do::Keep, "Leaves the project as it is")];
                    rows.push(Row { chips, ..line(format!("project:{i}"), format!("Remove {}? Its folder and files stay", crate::privacy::project(&pr.name)), RED) });
                    continue;
                }
                let chips = vec![("Remove", Do::Remove(i), "Forgets the project in Nova after you confirm; its folder and files stay")];
                let paused = if pr.paused { "Paused · " } else { "" };
                rows.push(Row { side: format!("{paused}{}", crate::privacy::place(&pr.folder)), tip: "Opens the project: new chats start in its folder with its defaults".into(), click: Some(Do::Open(i)), chips, ..line(format!("project:{i}"), crate::privacy::project(&pr.name), TEXT) });
            }
            if rows.is_empty() {
                rows.push(line("projects-none", "No projects yet: a project is a folder with its own instructions, pinned files, defaults and chats", DIM));
            }
            let make = if p.adding.is_some() { ("Create", Do::Name, "Makes the folder and adds the project") } else { ("New", Do::New, "Type a name; Nova makes a folder with it") };
            let side = self.config.projects_parent.as_ref().map_or(format!("in Documents{}Nova", std::path::MAIN_SEPARATOR), |d| format!("in {}", crate::privacy::place(d)));
            let folder = ("Folder", Do::Parent, "Pick the folder new projects are made in");
            rows.push(Row { field: true, side, chips: vec![make, folder], ..line("project-new", "New project", TEXT) });
            rows.push(Row { chips: vec![("Add", Do::Add, "Pick a folder you already have")], ..line("project-add", "Add a folder as a project", TEXT) });
        }
        let mut anchor_of = None;
        if !rows.is_empty() && view.w > 0.0 {
            let list = ui.well(view);
            let keyed = focused && p.adding.is_none() && p.menu.is_none() && !reading;
            let usable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].click.is_some() || !rows[i].chips.is_empty()).collect();
            let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
            if step_by != 0 && !usable.is_empty() {
                let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
                let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
                p.row = Some(usable[next]);
            }
            let activate = keyed && ui.key(NamedKey::Enter);
            if p.adding.is_some() && focused {
                if ui.key(NamedKey::Escape) {
                    p.adding = None;
                } else if ui.key(NamedKey::Enter) {
                    did = Some(Do::Name);
                }
            }
            let mut y = ui.scroll_top(&mut p.scroll, list, row * rows.len() as f32);
            for (i, r) in rows.iter().enumerate() {
                let at = Rect::new(list.x, y, list.w, row);
                y += row;
                let shown = at.intersect(&list);
                if shown.h < 1.0 {
                    continue;
                }
                let (live, lit) = (r.click.is_some() || !r.chips.is_empty(), focused && p.row == Some(i));
                if r.on || (live && (ui.hovered(shown) || lit)) {
                    ui.fill(shown, ui.px(ROUND), if r.on { SELECTED } else { HOVER });
                }
                let inset = ui.px(8.0);
                let label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
                let mut right = label.x + label.w;
                for (k, (word, act, tip)) in r.chips.iter().enumerate().rev() {
                    let key = format!("{}-{}", r.key, word.to_lowercase().replace(' ', "-"));
                    let c = match icon(act) {
                        Some(icon) => icon_chip(ui, &key, icon, right, at, list),
                        None => word_chip(ui, word, right, at, list),
                    };
                    right = c.x - ui.px(S8);
                    match icon(act) {
                        Some(_) => ui.hint(c.intersect(&list), &format!("{word}\n{tip}")),
                        None => ui.hint_row(c, shown, tip),
                    }
                    ui.describe(key, Role::Button, format!("{word}: {}", r.text), c);
                    if ui.clicked(c) || (activate && lit && k == 0 && r.click.is_none()) {
                        did = Some(act.clone());
                    }
                }
                let anchor = r.choice.as_ref().map(|value| choice_chip(ui, value, Rect { w: right - label.x, ..label }, at, list));
                if let Some(a) = anchor {
                    right = a.x - ui.px(8.0);
                    if let (Some(m), Some(Do::Pick(c))) = (p.menu.as_mut(), &r.click) {
                        m.1 = if m.0 == *c { a } else { m.1 };
                    }
                }
                if r.field && p.adding.is_some() {
                    connector_field(ui, p.input, (Rect { w: (right - label.x).max(0.0), ..label }, at, list), focused, "A name for its folder, like Taxes 2026", ("project-name", "The new project's name, Enter makes its folder, Esc cancels"));
                    continue;
                }
                let hit = Rect { w: (right - shown.x).max(0.0), ..shown };
                if !r.side.is_empty() {
                    let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.55);
                    let sw = ui.measure(&side, small, Font::Text);
                    ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(list));
                    right -= sw + ui.px(S12);
                }
                let text = Rect { w: (right - label.x).max(0.0), ..label };
                let fitted = ui.fit(&r.text, size, Font::Text, text.w);
                ui.text_in(&fitted, text, size, r.tone, Font::Text, Some(list));
                let tip = if r.tip.is_empty() && fitted != r.text { &r.text } else { &r.tip };
                if !tip.is_empty() {
                    ui.hint_row(hit, shown, tip);
                }
                let spoken = [r.text.as_str(), r.side.as_str(), r.choice.as_deref().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
                let hit = if anchor.is_some() { shown } else { hit };
                ui.describe(r.key.clone(), if r.choice.is_some() { Role::ComboBox } else if r.click.is_some() { Role::Button } else { Role::Label }, spoken, hit);
                if r.click.is_some() && (ui.clicked(hit) || (activate && lit)) {
                    (did, anchor_of) = (r.click.clone(), anchor);
                }
            }
            ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        }
        if open.is_some() && focused && !reading && !picking && p.typing.is_none() && p.adding.is_none() && p.menu.is_none() && ui.key(NamedKey::Escape) {
            did = Some(if viewing { Do::Shut } else { Do::Back });
        }
        let mut action = None;
        let say = |s: &mut Shell, ok: bool, said: String| (s.notice_ok, s.notice) = (ok, Some(said));
        match did {
            Some(Do::Open(i)) => {
                self.config.use_project(i);
                self.config.save();
                let pr = self.config.projects[i].clone();
                say(self, true, format!("New chats start in {}", crate::privacy::project(&pr.name)));
                let tab = if pr.coordinator.is_empty() { 0 } else { THREADS };
                (p.folder, p.tab, p.tab_glide, p.row, p.scroll) = (Some(pr.folder), tab, Rubber::new(tab as f32), None, Scroll::default());
            }
            Some(Do::Remove(i)) => self.removing = Some((format!("project:{}", self.config.projects[i].folder.display()), ui.time)),
            Some(Do::Keep) => self.removing = None,
            Some(Do::Forget(i)) => {
                self.removing = None;
                let gone = self.config.projects.remove(i);
                self.config.save();
                self.removed(format!("Removed the project {}; its folder stays", crate::privacy::project(&gone.name)), Undo::Project(i, gone));
            }
            Some(Do::New) => {
                (p.adding, p.row) = (Some(0), rows.iter().position(|r| r.field));
                ui.set_input(p.input, "");
            }
            Some(Do::Parent) => action = Some(Action::ProjectParent),
            Some(Do::Name) => match self.config.projects_parent.clone().or_else(|| crate::config::projects_dir(demo)).ok_or("Could not find your home folder".to_string()).and_then(|base| crate::config::new_project(&base, &ui.inputs[p.input].text())) {
                Ok(dir) => {
                    p.adding = None;
                    ui.set_input(p.input, "");
                    self.add_project(dir);
                }
                Err(e) => say(self, false, e),
            },
            Some(Do::Add) => action = Some(Action::AddProject),
            Some(Do::Back) => {
                self.memory_show(ui, p, None);
                (p.folder, p.row, p.scroll, p.menu) = (None, None, Scroll::default(), None);
            }
            Some(Do::Create(path)) => self.memory_create(ui, p, path, ""),
            Some(Do::Pin) => action = p.folder.clone().map(Action::PinFile),
            Some(Do::Unpin(k)) => {
                if let Some(i) = open {
                    let gone = self.config.projects[i].pinned.remove(k);
                    if p.file.as_ref().is_some_and(|f| f.path == gone) {
                        self.memory_show(ui, p, None);
                    }
                    self.config.save();
                }
            }
            Some(Do::File(_)) if demo => say(self, true, "The demo opens nothing".into()),
            Some(Do::File(path)) => self.memory_show(ui, p, Some((path, false))),
            Some(Do::Shut) => self.memory_show(ui, p, None),
            Some(Do::Pick(c)) => match (&mut p.menu, anchor_of) {
                (Some(m), _) if m.0 == c => m.2.closing = !m.2.closing,
                (_, Some(a)) => {
                    let list = [models(), EFFORTS, MODES, DOLLARS, DOLLARS][c];
                    let id = open.and_then(|i| self.config.projects.get(i)).map_or("", |pr| [&pr.model, &pr.effort, &pr.mode, &pr.budget[0], &pr.budget[1]][c].as_str());
                    let sel = list.iter().position(|m| m.1 == id).map_or(0, |k| k + 1);
                    p.menu = Some((c, a, Menu { sel, right: true, ..Menu::default() }));
                }
                _ => {}
            },
            Some(Do::Session(id)) => {
                self.open_aimed(ui, id);
                p.closing = !p.pinned;
            }
            Some(Do::Load(id)) => {
                action = Some(Action::Open(id));
                p.closing = !p.pinned;
            }
            Some(Do::Coordinate) => {
                action = p.folder.clone().map(Action::Coordinate);
                p.closing = !p.pinned && !demo;
            }
            Some(Do::Pause) => action = p.folder.clone().map(Action::Pause),
            Some(Do::Resolve(id, on)) => action = Some(Action::Resolve(id, on)),
            Some(Do::Folder) => action = p.folder.clone().map(Action::ProjectFolder),
            Some(Do::Notes) => action = p.folder.clone().map(|f| Action::NotesFolder(Some(f))),
            Some(Do::NoNotes) => {
                if let Some(i) = open {
                    self.config.projects[i].notes = None;
                    self.notes_moved();
                    say(self, true, "This project uses the notes folder from Settings".into());
                }
            }
            Some(Do::Unfolder(k)) => {
                if let Some(i) = open {
                    let gone = self.config.projects[i].folders.remove(k);
                    self.config.save();
                    say(self, true, format!("Took {} out of the project; its files stay", crate::privacy::place(&gone)));
                }
            }
            None => {}
        }
        if let (Some((c, anchor, mut menu)), Some(i)) = (p.menu.take(), open) {
            let list = [models(), EFFORTS, MODES, DOLLARS, DOLLARS][c];
            let items: Vec<String> = std::iter::once(unset(c).to_string()).chain(list.iter().map(|m| m.0.to_string())).collect();
            let widest = items.iter().map(|t| ui.measure(t, size, Font::Text)).fold(0.0, f32::max);
            match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
                Some(k) => {
                    menu.closing = true;
                    let pr = &mut self.config.projects[i];
                    *match c {
                        0 => &mut pr.model,
                        1 => &mut pr.effort,
                        2 => &mut pr.mode,
                        _ => &mut pr.budget[c - 3],
                    } = if k == 0 { String::new() } else { list[k - 1].1.to_string() };
                    self.config.save();
                }
                None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn making_a_chat_a_coordinator_says_what_changes_and_when() {
        assert_eq!(promoted("api", None, true, false), "Made the project api for this chat's folder. This chat coordinates it now");
        assert_eq!(promoted("api", Some("\"Lead\""), false, true), "This chat coordinates api once this turn and its background tasks end, and takes over the threads of \"Lead\", which stays in the session list");
    }

    #[test]
    fn a_thread_lands_in_the_group_that_says_what_it_needs() {
        let (open, done) = (Thread::default(), Thread { resolved: true, ..Thread::default() });
        let pr = Pr { open: true, ..Pr::default() };
        let name = |t: &Thread, chat, pr: Option<&Pr>, merging| GROUPS[group(t, chat, pr, merging)];
        assert_eq!(name(&open, Some((Status::Waiting, false)), Some(&pr), false), "Ready for review");
        assert_eq!(name(&open, Some((Status::Waiting, false)), Some(&pr), true), "Landing");
        assert_eq!(name(&open, Some((Status::Working, false)), Some(&pr), true), "Working");
        assert_eq!(name(&open, Some((Status::Working, true)), None, false), "Waiting on you", "a subagent's question counts");
        assert_eq!(name(&open, Some((Status::Error, false)), Some(&pr), false), "Waiting on you");
        assert_eq!(name(&open, Some((Status::Waiting, false)), Some(&Pr { draft: true, ..pr.clone() }), false), "Idle", "a draft is not ready");
        assert_eq!(name(&open, None, None, false), "Idle");
        assert_eq!(name(&done, Some((Status::Error, true)), Some(&pr), true), "Resolved");
    }
}
