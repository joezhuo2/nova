use super::*;
use crate::accounts::{self, CLAUDE};

pub(super) const ADD: usize = 200;
const ONE_LOGIN: &str = "One login only";
const ONE_LOGIN_TIP: &str = "This CLI keeps one login for the whole computer, so Nova cannot add another";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Row {
    Folder,
    Main(usize),
    Extra(usize),
    Add(usize),
    Single(usize),
}

pub(super) struct Line<'a> {
    pub name: &'a str,
    pub chip: &'a str,
    pub sign: Option<(String, String)>,
    pub active: bool,
    pub removable: bool,
    pub whose: &'a str,
}

fn own(name: &str) -> std::borrow::Cow<'_, str> {
    if name == accounts::DEFAULT || PROVIDERS.iter().any(|p| p.name == name) { name.into() } else { crate::privacy::account(name) }
}

#[derive(PartialEq)]
pub(super) enum Did {
    Nothing,
    Use,
    Remove,
    Sign,
}

pub fn provider_name(id: &str) -> &'static str {
    PROVIDERS.iter().find(|p| p.id == id).map_or("Claude", |p| p.name)
}

pub(super) fn claude_words(said: Option<String>, state: accounts::State) -> (String, bool) {
    let signed = state.signed || said.is_some();
    let pays = state.pays.filter(|_| said.is_none());
    (plan_words("Claude", signed, &accounts::State { pays, plan: said.or(state.plan), signed }), signed)
}

fn plan_words(name: &str, signed: bool, state: &accounts::State) -> String {
    match &state.plan {
        _ if !signed => "Sign in".into(),
        _ if state.pays == Some(true) => "API key".into(),
        Some(plan) => format!("{name} {}", crate::config::plan_name(plan)),
        None => "Signed in".into(),
    }
}

fn signed_words(chip: &str) -> Option<String> {
    Some(chip.to_lowercase()).filter(|c| c != "sign in").map(|c| if c == "signed in" { c } else { format!("signed in, {c}") })
}

impl Shell {
    pub(super) fn login_rows(&self, known: usize) -> Vec<Row> {
        let extras = |k: usize| (known..self.accounts.1.len()).filter(move |&i| self.accounts.1[i].provider() == PROVIDERS[k].id);
        let shown = (0..PROVIDERS.len()).filter(|&k| self.clis.1[k] || extras(k).next().is_some());
        let (many, single): (Vec<usize>, Vec<usize>) = shown.partition(|&k| accounts::login(PROVIDERS[k].id).is_some());
        let many = many.into_iter().flat_map(|k| std::iter::once(Row::Main(k)).chain(extras(k).map(Row::Extra)).chain([Row::Add(k)]));
        std::iter::once(Row::Folder).chain(many).chain(single.into_iter().map(Row::Single)).collect()
    }

    pub(super) fn login_head(&self, rows: &[Row], i: usize) -> Option<&'static str> {
        match rows.get(i)? {
            Row::Main(k) => Some(PROVIDERS[*k].name),
            Row::Single(_) => Some(ONE_LOGIN).filter(|_| i == 0 || !matches!(rows[i - 1], Row::Single(_))),
            _ => None,
        }
    }

    pub(super) fn login_row_words(&self, row: Row) -> String {
        match row {
            Row::Folder => "Open the accounts folder".into(),
            Row::Main(k) => format!("{}\tSign in to {} login account", accounts::main_name(PROVIDERS[k].id), PROVIDERS[k].name),
            Row::Extra(i) => format!("{}\t{} account", self.accounts.1[i].name, self.accounts.1[i].kind),
            Row::Add(k) => format!("Add a {} login\taccount subscription", PROVIDERS[k].name),
            Row::Single(k) => format!("Sign in to {}\tlogin account", PROVIDERS[k].name),
        }
    }

    pub fn use_login(&mut self, provider: &str, name: Option<String>) {
        if provider == CLAUDE {
            return self.use_account(name);
        }
        self.config.use_login(provider, name.as_deref());
        self.config.save();
        self.check_cli();
        let shown = self.config.login_of(provider).map_or_else(|| accounts::main_name(provider), String::from);
        (self.notice_ok, self.notice, self.accounts.0) = (true, Some(format!("New {} chats use {shown}", provider_name(provider))), true);
    }

    pub(super) fn account_row(&mut self, ui: &mut Ui, line: Line, key: String, (label, r, view): (Rect, Rect, Rect), (hit, picked): (bool, bool)) -> Did {
        let (size, small, row, node) = (ui.px(14.0), ui.px(12.0), r.h, ui.access.len());
        let shown = r.intersect(&view);
        let cross = Rect::new(label.x + label.w - ui.px(24.0), r.y, ui.px(24.0), row);
        let on_cross = line.removable && ui.hovered(cross.intersect(&view));
        let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == line.name && ui.time - t < CONFIRM_SECS);
        let mut on_chip = false;
        let mut chip = Rect::default();
        if confirm {
            let words = ui.fit(&format!("Click × again to remove {}", own(line.name)), size, Font::Text, label.w - ui.px(S32));
            ui.text_in(&words, label, size, RED, Font::Text, Some(view));
        } else {
            let right = label.x + label.w - if line.removable { ui.px(S32) } else { 0.0 };
            let cw = ui.measure(line.chip, small, Font::Text) + ui.px(S16);
            chip = Rect::new(right - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
            on_chip = line.sign.is_some() && ui.hovered(chip.intersect(&view));
            ui.fill(chip.intersect(&view), ui.px(ROUND), if on_chip { KEY_HOVER } else { super::super::KEY });
            ui.text_in(line.chip, Rect { x: chip.x + ui.px(S8), ..chip }, small, TEXT, Font::Text, Some(view));
            let name = ui.fit(&own(line.name), size, Font::Text, chip.x - label.x - ui.px(S32));
            let w = ui.text_in(&name, label, size, TEXT, Font::Text, Some(view));
            if line.active {
                ui.text_in(CHECK, Rect { x: label.x + w + ui.px(S8), ..label }, small, TEXT, Font::Icon, Some(view));
            }
        }
        if line.removable {
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: cross.x + (cross.w - w) * 0.5, ..cross }, small, if confirm || on_cross { RED } else { DIM }, Font::Icon, Some(view));
        }
        let use_it = if line.active { format!("New {} use this account", line.whose) } else { format!("Click to use this account for new {}", line.whose) };
        ui.hint(shown, match &line.sign {
            _ if on_cross => "Remove this account",
            Some((_, tip)) if on_chip => tip,
            _ => &use_it,
        });
        ui.describe(key, Role::RadioButton, format!("{}, {}", own(line.name), line.chip), shown);
        ui.access[node].value = Some(if line.active { "in use" } else { "not in use" }.into());
        if let Some((key, _)) = line.sign.filter(|_| !confirm) {
            ui.describe(key, Role::Button, format!("Sign in to {}", own(line.name)), chip.intersect(&view));
            ui.access[node + 1].value = signed_words(line.chip);
        }
        if hit && on_cross && confirm && ui.input.double {
            return Did::Nothing;
        }
        if hit && on_cross && confirm {
            self.removing = None;
            return Did::Remove;
        }
        if hit && on_cross {
            self.removing = Some((line.name.into(), ui.time));
            return Did::Nothing;
        }
        match (hit && on_chip, picked && !line.active) {
            (true, _) => Did::Sign,
            (_, true) => Did::Use,
            _ => Did::Nothing,
        }
    }

    pub(super) fn login_row(&mut self, ui: &mut Ui, p: &mut Panel, at: Row, (i, label, r, view): (usize, Rect, Rect, Rect), (focused, hit, picked): (bool, bool, bool)) -> Option<Action> {
        let node = ui.access.len();
        let shown = r.intersect(&view);
        let sign_line = |k: usize| std::iter::once(PROVIDERS[k].cmd).chain(PROVIDERS[k].login.iter().copied()).collect::<Vec<_>>().join(" ");
        let sign_tip = |k: usize| if PROVIDERS[k].login.is_empty() { format!("Opens {} in a console window, where it asks you to sign in", sign_line(k)) } else { format!("Opens {} in a console window", sign_line(k)) };
        match at {
            Row::Main(_) | Row::Extra(_) => {
                let (k, name) = match at {
                    Row::Extra(j) => (PROVIDERS.iter().position(|p| p.id == self.accounts.1[j].provider())?, Some(self.accounts.1[j].name.clone())),
                    Row::Main(k) => (k, None),
                    _ => return None,
                };
                let provider = &PROVIDERS[k];
                let key = accounts::join(provider.id, name.as_deref());
                let state = self.login_state(&key).unwrap_or_default();
                let signed = if name.is_some() { state.signed } else { self.signed.1.lock().unwrap()[k] };
                let chip = plan_words(provider.name, signed, &state);
                let shown_name = name.clone().unwrap_or_else(|| accounts::main_name(provider.id));
                let whose = format!("{} chats", provider.name);
                let line = Line { name: &shown_name, chip: &chip, sign: Some((format!("signin:{key}"), sign_tip(k))), active: self.default_key(provider.id) == key, removable: name.is_some(), whose: &whose };
                let active = line.active;
                match self.account_row(ui, line, format!("login:{key}"), (label, r, view), (hit, picked)) {
                    Did::Nothing => None,
                    Did::Use => Some(Action::UseLogin(provider.id, name)),
                    Did::Sign => Some(Action::SignIn(provider.id, name)),
                    Did::Remove => {
                        accounts::remove(&shown_name);
                        self.accounts.0 = true;
                        active.then_some(Action::UseLogin(provider.id, None))
                    }
                }
            }
            Row::Add(k) if p.adding == Some(ADD + k) => {
                let about = format!("Name for this {} login, Enter adds it, Esc cancels", PROVIDERS[k].name);
                connector_field(ui, p.input, (label, r, view), focused, "Name for this login", ("account-field", &about));
                if ui.input.pressed && !ui.hovered(shown) {
                    p.adding = None;
                }
                None
            }
            Row::Add(k) => {
                let name = PROVIDERS[k].name;
                add_row(ui, &format!("Add a {name} login…"), &format!("login-add:{}", PROVIDERS[k].id), label, r, view);
                ui.hint(shown, &format!("Another {name} sign-in with its own folder. It takes over your {name} settings and instructions; the sign-in opens next"));
                ui.describe(format!("login-add:{}", PROVIDERS[k].id), Role::Button, format!("Add a {name} login"), shown);
                if picked {
                    (p.adding, self.row) = (Some(ADD + k), Some(i));
                    ui.set_input(p.input, "");
                }
                None
            }
            Row::Single(k) => {
                let (provider, signed) = (&PROVIDERS[k], self.signed.1.lock().unwrap()[k]);
                let words = plan_words(provider.name, signed, &self.login_state(provider.id).unwrap_or_default());
                let chip = word_chip(ui, &words, label.x + label.w, r, view);
                row_name(ui, provider.name, label, chip.x, TEXT, view);
                ui.hint(shown, &format!("{}. {ONE_LOGIN_TIP}", sign_tip(k)));
                ui.describe(format!("signin:{}", PROVIDERS[k].id), Role::Button, format!("Sign in to {}", provider.name), shown);
                ui.access[node].value = signed_words(&words);
                picked.then(|| Action::SignIn(PROVIDERS[k].id, None))
            }
            Row::Folder => {
                row_name(ui, "Open the accounts folder…", label, f32::INFINITY, TEXT, view);
                ui.hint(shown, "Each account is a .env file of variables: edit one to change it");
                ui.describe("accounts-folder", Role::Button, "Open the accounts folder", shown);
                if let Some(dir) = accounts::folder().filter(|_| picked) {
                    _ = std::fs::create_dir_all(&dir);
                    _ = crate::platform::open(&dir);
                }
                None
            }
        }
    }

    pub(super) fn add_login(&mut self, k: usize, name: &str) -> Option<Action> {
        let p = &PROVIDERS[k];
        match accounts::create(&accounts::login_kind(p), name) {
            Ok((name, _)) => {
                self.use_login(p.id, Some(name.clone()));
                Some(Action::SignIn(p.id, Some(name)))
            }
            Err(e) => {
                (self.notice_ok, self.notice) = (false, Some(e));
                None
            }
        }
    }

    pub(super) fn in_use(&self, store: &Store, target: Option<&Agent>) -> (Option<Usage>, BTreeMap<String, Limits>, BTreeMap<String, String>) {
        let own = target.map(|a| self.own_key(store, a));
        let key = |provider: &str| own.clone().filter(|k| accounts::split(k).0 == provider).unwrap_or_else(|| self.default_key(provider));
        let limits = PROVIDERS.iter().filter_map(|p| Some((p.id.to_string(), store.limits.get(&key(p.id))?.clone()))).collect();
        let spare = |k: &String| k.contains('/') || self.has_spare(k);
        let names = std::iter::once(CLAUDE).chain(PROVIDERS.iter().map(|p| p.id)).map(|p| (p.to_string(), key(p))).filter(|n| spare(&n.1)).map(|(p, k)| (p, crate::agents::handoff::login_label(&k))).collect();
        (store.usage_of(&key(CLAUDE)), limits, names)
    }
}

pub(super) fn name_sets(sets: &mut [RingSet], names: &BTreeMap<String, String>) {
    for s in sets {
        if let Some(name) = names.get(s.0) {
            let rest = s.3.strip_prefix(s.1).map_or(s.3.as_str(), |t| t.trim_start_matches('\n'));
            s.3 = [name.as_str(), rest].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        }
    }
}
