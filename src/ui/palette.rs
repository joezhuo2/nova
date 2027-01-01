use super::*;

#[derive(Clone)]
pub(super) enum Run {
    More(&'static str),
    Card(usize),
    Key(&'static str),
    Setting(usize, String),
    Chat(String),
    Said(String, String),
}

#[derive(Clone)]
pub(super) struct Command {
    pub(super) text: String,
    pub(super) key: String,
    pub(super) id: String,
    pub(super) run: Option<Run>,
    pub(super) off: bool,
}

pub(super) fn rank(name: &str, about: &str, q: &str) -> Option<u8> {
    let (name, q) = (name.to_lowercase(), q.trim().to_lowercase());
    if name.starts_with(&q) {
        return Some(0);
    }
    let starts: Vec<usize> = name.char_indices().filter(|&(i, _)| !name[..i].ends_with(char::is_alphanumeric)).map(|(i, _)| i).collect();
    if starts.iter().any(|&i| name[i..].starts_with(&q)) {
        return Some(1);
    }
    let mut rest = q.chars().filter(|c| !c.is_whitespace()).peekable();
    let mut leads = true;
    for (i, c) in name.char_indices() {
        if rest.next_if_eq(&c).is_some() {
            leads &= starts.contains(&i);
        }
    }
    match (rest.peek().is_none(), leads) {
        (true, true) => Some(2),
        _ if name.contains(&q) => Some(3),
        (true, false) => Some(4),
        _ => about.to_lowercase().contains(&q).then_some(5),
    }
}

impl Shell {
    pub(super) fn open_palette(&mut self, ui: &mut Ui) {
        ui.set_input(self.palette_input, "");
        (self.palette_chats, self.palette_said) = (None, None);
        self.more.iter_mut().chain(&mut self.speed).chain(&mut self.roles_menu).for_each(|m| m.closing = true);
        if let Some(p) = &mut self.pick {
            p.2.closing = true;
        }
        self.card_menus().into_iter().for_each(|m| m.1.closing = true);
        (self.focus, self.usage_open) = (None, false);
        self.palette = Some(Menu { rows: 12, ..Menu::default() });
    }

    pub(super) fn open_setting(&mut self, ui: &mut Ui, row: usize, name: &str) {
        crate::voice::look();
        self.focus_on(ui, "", Panel { settings: true, ..Panel::default() });
        ui.set_input(self.search_input, name);
        self.row = Some(row);
    }

    pub(super) fn commands(&mut self, ui: &Ui, v: &View, tasks: usize, card: &[(String, &'static str)], chat: bool, query: &str) -> Vec<Command> {
        let more: Vec<(String, &'static str)> = self.more_items(tasks).into_iter().chain(self.tab_items(tasks)).chain([(format!("{FEEDBACK} New issue\tWrite a GitHub issue for one of your projects"), "issue")]).collect();
        let taken: Vec<&str> = more.iter().chain(card).map(|m| m.1).collect();
        let hotkey = |id: &str| HOTKEYS.iter().find(|h| h.0 == id).map_or(String::new(), |h| self.config.key(h.0).to_string());
        let trim = |text: &str, key: &str| text.strip_suffix(&format!(" · {key}")).filter(|_| !key.is_empty()).unwrap_or(text).to_string();
        let mut all: Vec<(&str, Command)> = Vec::new();
        for (k, (text, id)) in card.iter().enumerate().filter(|(_, m)| !m.1.is_empty()) {
            let key = hotkey(id);
            all.push(("This chat", Command { text: trim(text, &key), id: format!("card:{id}"), key, run: Some(Run::Card(k)), off: false }));
        }
        for (text, id) in more.iter().filter(|m| !m.1.is_empty()) {
            let key = hotkey(id);
            all.push(("More", Command { text: trim(text, &key), id: format!("more:{id}"), key, run: Some(Run::More(id)), off: false }));
        }
        let asked = (query.trim().to_string(), v.store.agents.len());
        let kept = self.palette_chats.take().filter(|k| k.0 == asked && ui.time - k.1 < 0.5);
        let mut chats = kept.as_ref().map_or(Vec::new(), |k| k.2.clone());
        let list = if kept.is_some() { Vec::new() } else { self.sessions.list(v.store, &self.config) };
        for (n, a) in list.into_iter().enumerate() {
            let named = privacy::agent(a);
            let title = if a.title.is_empty() { "Untitled agent" } else { &*named };
            let about = format!("{} · {}", crate::config::folder_shown(&a.home).unwrap_or_default(), a.status.label());
            let shown = match query.trim().is_empty() {
                true => n < PALETTE_SESSIONS || self.palette_recent.iter().any(|r| r.strip_prefix("chat:") == Some(&a.id)),
                false => rank(&privacy::unmasked(title), &privacy::unmasked(&about), query).is_some(),
            };
            if !shown {
                continue;
            }
            let text = format!("{} {title}\t{about}", inspect::status_icon(a.status));
            chats.push(Command { text, key: String::new(), id: format!("chat:{}", a.id), run: Some(Run::Chat(a.id.clone())), off: false });
        }
        self.palette_chats = Some((asked, kept.map_or(ui.time, |k| k.1), chats.clone()));
        all.extend(chats.into_iter().map(|c| ("Sessions", c)));
        let asking = v.store.agents.iter().any(|a| a.pending_permission.is_some());
        let mut group = "";
        for (i, &(id, name, _)) in HOTKEYS.iter().enumerate() {
            group = subheading(i, 0, 0, [0; 3], [usize::MAX; 5]).unwrap_or(group);
            if matches!(id, "show" | "palette" | "peek") || taken.contains(&id) {
                continue;
            }
            let key = self.config.key(id).to_string();
            let answer = matches!(id, "allow" | "deny");
            let needs_chat = matches!(group, "Chat" | "Chat card" | "Message box") && !answer && id != "chrome";
            let off = key.is_empty() || (needs_chat && !chat) || (answer && !asking) || (id == "folder" && chat) || (matches!(id, "model" | "effort" | "mode" | "folder") && !self.sets_agents());
            all.push((group, Command { text: format!("{CHEVRON_RIGHT} {name}"), key, id: format!("key:{id}"), run: Some(Run::Key(id)), off }));
        }
        let s = self.setting_rows(ui);
        for (t, rows) in s.sections.iter().enumerate() {
            let dispatch = s.away.iter().position(|r| *r == remote_rows::Row::Dispatch).map(|j| s.limits + 9 + j);
            for &i in rows.iter().filter(|&&i| i >= HOTKEYS.len() && Some(i) != dispatch) {
                let words = self.setting_words(i, [s.colors, s.launch, s.items], &s.color_rows, &s.logins, &s.model_rows);
                let name = words.split('\t').next().unwrap_or_default().to_string();
                if !name.is_empty() {
                    all.push(("Settings", Command { text: format!("{GEAR} {name}\t{}", SETTINGS_TABS[t]), key: String::new(), id: format!("set:{i}"), run: Some(Run::Setting(i, name)), off: false }));
                }
            }
        }
        let heading = |name: &str| Command { text: format!("{}{name}", super::super::HEAD), key: String::new(), id: String::new(), run: None, off: false };
        let mut out = Vec::new();
        if query.trim().is_empty() {
            let recent: Vec<Command> = self.palette_recent.iter().filter_map(|r| all.iter().find(|c| c.1.id == *r)).map(|c| c.1.clone()).collect();
            if !recent.is_empty() {
                out.push(heading("Recent"));
                out.extend(recent);
            }
            let (mut last, mut sessions) = ("", 0);
            for (group, c) in all {
                sessions += usize::from(group == "Sessions");
                if sessions > PALETTE_SESSIONS && group == "Sessions" {
                    continue;
                }
                if group != last {
                    out.push(heading(group));
                    last = group;
                }
                out.push(c);
            }
            return out;
        }
        let mut hits: Vec<(u8, bool, Command)> = all
            .into_iter()
            .filter_map(|(_, c)| {
                let text = privacy::unmasked(&c.text);
                let (name, about) = text.split_once('\t').unwrap_or((&text, ""));
                let hit = rank(name.trim_start_matches(|ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch)).trim_start(), about, query)?;
                Some((hit, c.off, c))
            })
            .collect();
        hits.sort_by_key(|h| (h.0, h.1));
        hits.truncate(PALETTE_HITS);
        let (said, done) = self.said(v.store, query.trim());
        let close = if said.is_empty() { hits.len() } else { hits.partition_point(|h| h.0 < LOOSE) };
        let loose = hits.split_off(close);
        out.extend(hits.into_iter().map(|h| h.2));
        let note = |text: &str| Command { text: text.into(), key: String::new(), id: String::new(), run: None, off: true };
        if !said.is_empty() || !done {
            out.push(heading("In messages"));
        }
        out.extend(said.into_iter().map(|h| {
            let title = h.title.lines().next().filter(|t| !t.is_empty()).map_or("Untitled agent".into(), |t| privacy::chat(&h.id, t).into_owned());
            Command { text: format!("{FIND} {title}\t{}", h.line), key: String::new(), id: format!("chat:{}", h.id), run: Some(Run::Said(h.id, query.trim().to_lowercase())), off: false }
        }));
        if !done {
            out.push(note("Searching the saved chats…"));
        }
        if !loose.is_empty() {
            out.push(heading("Other matches"));
            out.extend(loose.into_iter().map(|h| h.2));
        }
        if done && out.is_empty() {
            out.push(note("No matches"));
        }
        out
    }

    pub(super) fn said(&mut self, store: &Store, query: &str) -> (Vec<search::Hit>, bool) {
        let q = query.to_lowercase();
        if q.chars().count() < 3 {
            self.palette_said = None;
            return (Vec::new(), true);
        }
        if self.palette_said.as_ref().is_none_or(|s| s.0 != q) {
            let roots = if self.pilot.demo || cfg!(test) { Vec::new() } else { self.roots.clone() };
            self.palette_said = Some((q.clone(), search::in_store(store, &q), search::start(roots, q)));
        }
        let Some((_, live, found)) = &self.palette_said else { return (Vec::new(), true) };
        let found = found.lock().unwrap_or_else(|e| e.into_inner());
        let saved = found.hits.iter().filter(|h| !live.iter().any(|l| l.id == h.id));
        (live.iter().chain(saved).take(PALETTE_SAID).cloned().collect(), found.done)
    }

    pub(super) fn palette(&mut self, ui: &mut Ui, v: &View, target: Option<&Agent>, tasks: usize) -> Option<Action> {
        let mut menu = self.palette.take()?;
        let live = !menu.closing;
        let e = bezier(EASE, ui.transition("palette", live, if live { BASE } else { FAST }));
        let (size, w) = (ui.px(14.0), (ui.size.x - ui.px(12.0)).min(ui.px(560.0)));
        let field = Rect::new(((ui.size.x - w) * 0.5).round(), (ui.px(super::super::CAPTION + 40.0) - (1.0 - e) * ui.px(8.0)).round(), w, ui.px(ROW_HEAD));
        let chat = self.panels.last().filter(|p| self.open && !p.closing && !p.card()).and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
        let card = match chat {
            Some(a) => self.card_items(v, a, v.store.orchestrated(&a.id).is_some() && self.config.shared_memory),
            None => Vec::new(),
        };
        let query = ui.inputs[self.palette_input].text();
        let list = self.commands(ui, v, tasks, &card, chat.is_some(), &query);
        menu.locked = list.iter().enumerate().filter(|c| c.1.off).map(|c| c.0).collect();
        menu.keys = list.iter().map(|c| c.key.clone()).collect();
        if live && (ui.key(NamedKey::Escape) || shortcut(ui, self.config.key("palette"))) {
            menu.closing = true;
        }
        let items: Vec<String> = list.iter().map(|c| c.text.clone()).collect();
        let picked = ui.menu(&mut menu, field, false, w, &items);
        let alpha = ui.alpha;
        ui.alpha *= e;
        ui.popup(field, ui.px(ROUND_CARD), e);
        ui.occlude(field);
        let pad = ui.px(S16);
        let icon_w = ui.measure(FIND, size, Font::Icon) + ui.px(S8);
        ui.text_in(FIND, Rect { x: field.x + pad, ..field }, size, DIM, Font::Icon, Some(field));
        let line = (size * LINE).round();
        let text = Rect::new(field.x + pad + icon_w, field.y + ((field.h - line) * 0.5).round(), field.w - pad * 2.0 - icon_w, line);
        if live && !menu.closing {
            ui.input.keys.retain(|k| !matches!(k, Key::Named(NamedKey::Enter | NamedKey::Tab | NamedKey::ArrowUp | NamedKey::ArrowDown)));
            ui.input_field(self.palette_input, text, size);
        } else {
            ui.input_text(self.palette_input, text, size);
        }
        if ui.inputs[self.palette_input].text().is_empty() {
            ui.text_in("Search sessions, messages, actions and settings", Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        }
        let node = ui.access.len();
        ui.describe("palette-search", Role::SearchInput, "Command palette: search sessions, messages, actions, settings and hotkeys", field);
        ui.access[node].value = Some(query.clone());
        ui.alpha = alpha;
        if ui.inputs[self.palette_input].text() != query {
            menu.to_top();
        }
        if live && strayed(ui, &menu, field) {
            menu.closing = true;
        }
        let run = picked.and_then(|i| list.into_iter().nth(i)).and_then(|c| Some((c.run?, c.id)));
        menu.closing |= run.is_some();
        if !menu.done() {
            self.palette = Some(menu);
        }
        let (run, id) = run?;
        self.palette_recent.retain(|r| *r != id);
        self.palette_recent.insert(0, id);
        self.palette_recent.truncate(PALETTE_RECENT);
        match run {
            Run::More(id) => return self.more_run(ui, id, target),
            Run::Card(k) => return chat.and_then(|a| self.card_run(ui, a, field, &card, k)),
            Run::Key(id) => self.replay = Some(self.config.key(id).to_string()),
            Run::Setting(i, name) => self.open_setting(ui, i, &name),
            Run::Chat(id) => return Some(self.fly_to(id, None)),
            Run::Said(id, query) => return Some(self.fly_to(id, Some(query))),
        }
        None
    }

    pub(super) fn fly_to(&mut self, id: String, query: Option<String>) -> Action {
        self.fly = Some((id.clone(), Instant::now()));
        self.find = query.map(|q| (id.clone(), q));
        Action::Open(id)
    }
}
