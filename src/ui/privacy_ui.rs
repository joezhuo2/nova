use super::*;
use crate::privacy::{self, Kind, Name};

const HIDE: &str = "\u{ED1A}";
pub(super) const ROW: [&str; 2] = ["Privacy mode", "Hides chat, project and folder names, paths, account details and keys. Messages stay readable"];
pub(super) const SEES: &str = "Sees browser shares and OBS";
const SEES_TIP: &str = "Hides names, paths and account details while a browser shares your screen or OBS is open. Nova may miss other apps, such as Discord: choose Always for those";

pub(super) fn tip(mode: &str) -> &'static str {
    if mode == privacy::SHARING { SEES_TIP } else { ROW[1] }
}

impl Shell {
    pub fn guard(&mut self, store: &Store) {
        let turned = privacy::set(&self.config.privacy, self.sharing.as_deref());
        if !privacy::on() {
            return;
        }
        if turned {
            crate::toast::sweep();
            self.notice = None;
        }
        let mut seen = 0;
        self.names(store, &mut |n| seen = n.mark(seen));
        if turned || self.learned != seen {
            self.learned = seen;
            self.names(store, &mut |n| n.learn());
        }
    }

    fn names(&self, store: &Store, each: &mut dyn FnMut(Name)) {
        let c = &self.config;
        for p in &c.projects {
            each(Name::Text(Kind::Project, "", &p.name));
            std::iter::once(&p.folder).chain(&p.folders).for_each(|f| each(Name::Dir(f)));
            p.threads.iter().for_each(|t| each(Name::Text(Kind::Chat, &t.id, &t.title)));
        }
        for h in &c.remotes {
            each(Name::Text(Kind::Server, "", &h.name));
            each(Name::Text(Kind::Server, "", h.remote.target()));
            each(Name::Text(Kind::Server, "", h.remote.target().rsplit('@').next().unwrap_or_default()));
        }
        let archived = c.archived_folders.iter().map(|f| &f.0);
        let own = c.folder.iter().chain(&c.recent).chain(&c.folder_order).chain(&c.add_dirs).chain(&c.remote_folders).chain(&c.dispatch).chain(&c.projects_parent).chain(archived);
        own.for_each(|f| each(Name::Dir(f)));
        for a in &store.agents {
            each(Name::Text(Kind::Chat, &a.id, &a.title));
            each(Name::Text(Kind::Chat, "", &a.name));
            [&a.home, &a.folder].into_iter().chain(&a.dirs).for_each(|f| each(Name::Dir(f)));
        }
        for s in &c.schedules {
            each(Name::Text(Kind::Chat, s.chat.as_deref().unwrap_or_default(), &s.title));
            s.folder.iter().for_each(|f| each(Name::Dir(f)));
        }
        self.accounts.1.iter().filter(|a| a.name != crate::accounts::DEFAULT).for_each(|a| each(Name::Text(Kind::Account, "", &a.name)));
        self.importing.0.iter().for_each(|o| crate::ui::sessions::old_names(o, each));
        self.sessions.names(each);
        self.history.names(each);
        self.code.names(each);
    }

    pub(super) fn turn_privacy(&mut self) {
        let always = self.config.privacy == privacy::ALWAYS;
        self.config.privacy = if always { privacy::DEFAULT } else { privacy::ALWAYS }.into();
        self.config.save();
        let name = privacy::MODES.iter().find(|m| m.1 == self.config.privacy).map_or("", |m| m.0);
        (self.notice_ok, self.notice) = (true, Some(format!("{}: {name}", ROW[0])));
    }

    pub(super) fn privacy_sign(&mut self, ui: &mut Ui, r: Rect) {
        if !privacy::on() {
            return;
        }
        ui.hits.push(r);
        let hovered = ui.hovered(r);
        if hovered {
            ui.fill(r, 0.0, HOVER);
        }
        let size = ui.px(14.0);
        let w = ui.measure(HIDE, size, Font::Icon);
        ui.text_in(HIDE, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, size, if hovered { TEXT } else { DIM }, Font::Icon, None);
        let why = privacy::why();
        ui.hint(r, &why);
        ui.describe("chrome:privacy", Role::Button, why, r);
        if ui.clicked(r) {
            let row = HOTKEYS.len() + 1 + TOGGLES.iter().position(|t| t.1 == TrayEvent::Privacy).unwrap_or(0);
            self.open_setting(ui, row, ROW[0]);
        }
    }
}
