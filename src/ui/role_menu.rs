use super::*;
use crate::roles::{self, ROLES};

const ROLE: &str = "\u{E7BE}";
const ICONS: [&str; ROLES.len()] = ["\u{EB3C}", "\u{EBE8}", "\u{EC4A}", VIEW, SHIELD, "\u{EA80}", "\u{E709}"];
const LEAD_TIP: &str = "Splits what you ask into threads and keeps you updated.";
const NO_PROJECT: &str = "A coordinator works in a project: pick a project's folder on the bar, or add one in More > Code > Projects";

pub(super) fn worn(id: &str) -> Option<(&'static str, &'static str)> {
    ROLES.iter().position(|r| r.id == id).map(|i| (ICONS[i], ROLES[i].name))
}

pub(super) fn tone(model: &str) -> [u8; 4] {
    let [_, red, green, blue] = model_rgb(model).to_be_bytes();
    [red, green, blue, 255]
}

#[derive(Default)]
pub(super) struct Wearer {
    chat: Option<(String, String)>,
    lead: Option<Result<Option<PathBuf>, String>>,
}

impl Shell {
    pub fn role_of(&self, id: &str) -> &str {
        self.roled.get(id).map_or("", |r| &r.0)
    }

    pub fn keep_role(&mut self, id: &str, role: &str, told: &str) {
        let now = (role.to_string(), told.to_string());
        if self.roled.get(id).cloned().unwrap_or_default() != now {
            self.sessions.keep_role(id, role, told);
            self.roled.insert(id.into(), now);
        }
    }

    pub fn pick_role(&mut self, id: &str, role: &str) {
        let told = self.roled.get(id).map_or(String::new(), |r| r.1.clone());
        self.keep_role(id, role, &told);
    }

    pub fn role_note(&self, (role, told): (&str, &str), text: &str) -> Option<String> {
        roles::note(role, told, text, |k| roles::rules(k, [self.config.idle_cpu, self.config.idle_memory]))
    }

    pub fn role_due(&self, id: &str, text: &str) -> Option<String> {
        let (role, told) = self.roled.get(id)?;
        self.role_note((role, told), text)
    }

    pub fn role_told(&mut self, id: &str) {
        let role = self.role_of(id).to_string();
        self.keep_role(id, &role, &role);
    }

    pub fn role_lost(&mut self, id: &str) {
        let role = self.role_of(id).to_string();
        self.keep_role(id, &role, "");
    }

    pub fn carry_role(&mut self, from: &str, to: &str, told: bool) {
        if let Some((role, was)) = self.roled.get(from).filter(|_| from != to).cloned() {
            self.keep_role(to, &role, if told { &was } else { "" });
        }
    }

    pub(super) fn seat_role(&mut self, store: &Store) {
        let chat = self.panels.last().filter(|_| self.open).and_then(|p| p.aim.as_deref()).and_then(|id| store.get(id));
        let chat = chat.and_then(|a| a.parent.as_deref().map_or(Some(a), |p| store.get(p))).filter(|a| a.cloud.is_none());
        let lead = self.roles_menu.is_some().then(|| match chat {
            Some(a) => match (self.config.project_of(&a.id), crate::agents::acp::provider(&a.model)) {
                (Some(p), _) if p.coordinator == a.id => Err(format!("This chat already coordinates {}", crate::privacy::project(&p.name))),
                (Some(p), _) => Err(format!("This chat is a thread of {}, so it cannot coordinate too", crate::privacy::project(&p.name))),
                (None, Some((p, _))) => Err(projects::not_claude(p.name)),
                (None, None) if self.can_lead(store, a) => Ok(None),
                _ => Err("A chat that another chat started, or that runs over SSH or WSL, cannot coordinate".into()),
            },
            None => {
                let folder = self.config.folder.as_ref();
                let project = folder.and_then(|f| self.config.projects.iter().find(|p| p.folder == *f || p.folders.contains(f)));
                project.map(|p| Some(p.folder.clone())).ok_or_else(|| NO_PROJECT.into())
            }
        });
        self.wearer = Wearer { chat: chat.map(|a| (a.id.clone(), a.model.clone())), lead };
    }

    fn role_on(&self) -> &str {
        self.wearer.chat.as_ref().map_or(&self.next_role, |c| self.role_of(&c.0))
    }

    pub(super) fn role_button(&mut self, ui: &mut Ui, r: Rect, (size, round): (f32, f32), target: Option<&Agent>) -> bool {
        let clicked = ui.round_button(r, round);
        let on = ROLES.iter().position(|x| x.id == self.role_on());
        let model = self.wearer.chat.as_ref().map_or_else(|| self.setting(Pick::Model, target), |c| c.1.clone());
        let tone = if on.is_some() { tone(&model) } else if self.roles_menu.is_some() { TEXT } else { DIM };
        ui.press_icon("bar:role", r, on.map_or(ROLE, |i| ICONS[i]), size, tone);
        let tip = match (&self.wearer.chat, on.map(|i| ROLES[i].name)) {
            (Some(_), Some(on)) => format!("This chat's specialization is {on}. A change applies from your next message"),
            (Some(_), None) => "This chat has no specialization. Click to pick one, which applies from your next message".to_string(),
            (None, Some(on)) => format!("The next new chat starts with the specialization {on}"),
            (None, None) => "Specialization for the next new chat, such as UI review or bug hunt: none".to_string(),
        };
        if self.roles_menu.is_none() {
            ui.hint(r, &tip);
        }
        ui.describe("role", Role::Button, tip, r);
        clicked
    }

    pub(super) fn role_flip(&mut self) {
        match &mut self.roles_menu {
            Some(m) => m.closing = !m.closing,
            None => self.roles_menu = Some(Menu { tips: true, ..Menu::default() }),
        }
    }

    pub(super) fn role_menu(&mut self, ui: &mut Ui, anchor: Rect) -> Option<Action> {
        let mut menu = self.roles_menu.take()?;
        let mut action = None;
        let on = self.role_on().to_string();
        let lead = self.wearer.lead.take();
        let why = lead.as_ref().and_then(|l| l.as_ref().err().cloned());
        let (name, own) = match self.wearer.chat {
            Some(_) => ("Make coordinator", " This chat keeps its messages; its session restarts."),
            None => ("New coordinator", " Starts a new chat that coordinates the bar's project."),
        };
        let about = why.clone().unwrap_or_else(|| format!("{LEAD_TIP}{own}"));
        let mut items: Vec<(&str, &str, &str, Option<bool>)> = ROLES.iter().zip(ICONS).map(|(r, icon)| (icon, r.name, r.tip, Some(r.id == on))).collect();
        items.push((projects::PROJECTS, name, &about, None));
        menu.locked = if why.is_some() { vec![ROLES.len()] } else { Vec::new() };
        match icon_menu(ui, &mut menu, anchor, &items) {
            Some(i) if i < ROLES.len() => {
                let role = if ROLES[i].id == on { "" } else { ROLES[i].id };
                match self.wearer.chat.as_ref().map(|c| c.0.clone()) {
                    Some(id) => self.pick_role(&id, role),
                    None => self.next_role = role.into(),
                }
            }
            Some(_) => {
                menu.closing = true;
                action = match (lead, &self.wearer.chat) {
                    (Some(Ok(Some(folder))), _) => Some(Action::Coordinate(folder)),
                    (Some(Ok(None)), Some(c)) => Some(Action::Promote(c.0.clone())),
                    _ => None,
                };
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.roles_menu = Some(menu);
        }
        action
    }
}
