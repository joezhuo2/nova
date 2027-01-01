use super::*;

pub(super) fn subheading(i: usize, fade_row: usize, colors: usize, [launch, limits, rules]: [usize; 3], providers: [usize; 5]) -> Option<&'static str> {
    if let Some(h) = HOTKEYS.get(i) {
        return match h.0 {
            "allow" => Some("Chat"),
            "messages" => Some("Chat card"),
            "next_agent" => Some("Scene"),
            "model" => Some("New agents"),
            "settings" => Some("Nova"),
            "auto_fix" => Some("Pull requests"),
            "editor" => Some("Message box"),
            _ => None,
        };
    }
    match i.checked_sub(HOTKEYS.len() + 1).and_then(|t| TOGGLES.get(t)).map(|t| t.1) {
        Some(TrayEvent::ReduceMotion) => Some("Display"),
        Some(TrayEvent::Layout) => Some("Look"),
        Some(TrayEvent::AlertPermission) => Some("What to tell you"),
        Some(TrayEvent::AlertSubagents) => Some("Which agents"),
        Some(TrayEvent::AlertSound) => Some("Sound and quiet times"),
        Some(TrayEvent::HoverTips) => Some("Scene and bar"),
        Some(TrayEvent::Privacy) => Some("Privacy"),
        Some(TrayEvent::AutoUpdate) => Some("App"),
        Some(_) => None,
        None if i == fade_row => Some("Strands"),
        None if i == fade_row + 3 => Some("Terminal and editor"),
        None if i == fade_row + 5 && !voice_rows::ROWS.is_empty() => Some("Listening"),
        None if i == fade_row + 7 && !voice_rows::ROWS.is_empty() => Some("Reading aloud"),
        None if i == colors && colors < launch => Some("Strand colours"),
        None if launch == 0 => None,
        None if i == launch => Some("Agents"),
        None if i == launch + MERGE_ROW - 3 => Some("Pull requests"),
        None if i == launch + MERGE_ROW + 1 => Some("Chats"),
        None if i == launch + MERGE_ROW + 3 => Some("Unified agents"),
        None if i == launch + LAUNCH.len() => Some("Folders and environment"),
        None if i == limits => Some("Limits and prompt"),
        None if i == limits + 6 => Some("Ultracode"),
        None if i == limits + 8 => Some("Machines"),
        None if i == limits + 9 => Some("Remote control"),
        None if i == rules => Some(standard_rows::HEADING),
        None if i == providers[0] => Some("Providers"),
        None if i == providers[1] => Some("Usage on the bar"),
        None if i == providers[2] => Some("When one runs out"),
        None if i == providers[3] => Some("Models"),
        None if i == providers[4] => Some(local_rows::HEAD),
        None => None,
    }
}

pub(super) fn alert_kind(e: TrayEvent) -> bool {
    use TrayEvent::*;
    matches!(e, AlertPermission | AlertQuestion | AlertPlan | AlertFinished | AlertFailed | UsageAlerts | AlertLimit | AlertUpdates | AlertRunning)
}

pub(super) fn alert_row(e: TrayEvent) -> bool {
    use TrayEvent::*;
    alert_kind(e) || matches!(e, Notifications | AlertSubagents | AlertScripted | AlertSound | QuietFullscreen | QuietHours)
}

pub(super) fn to_hsv(rgb: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|s| ((rgb >> s) & 0xFF) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let turn = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [turn / 6.0, if max == 0.0 { 0.0 } else { d / max }, max]
}

pub(super) fn from_hsv([h, s, v]: [f32; 3]) -> u32 {
    let part = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    part(5.0) << 16 | part(3.0) << 8 | part(1.0)
}

pub(super) fn nudge([h, s, v]: [f32; 3], hue: bool, x: f32, y: f32, floor: f32) -> [f32; 3] {
    if hue { [(h + x + y).clamp(0.0, 0.999), s, v] } else { [h, (s + x).clamp(0.0, 1.0), (v + y).clamp(floor, 1.0)] }
}

pub(super) fn item_key(i: usize, colors: usize) -> String {
    match HOTKEYS.get(i) {
        Some(h) => format!("hotkey:{}", h.0),
        None if i == HOTKEYS.len() => "restore".into(),
        None if i == HOTKEYS.len() + 1 + TOGGLES.len() => "fade".into(),
        None if i == HOTKEYS.len() + 2 + TOGGLES.len() => "strands".into(),
        None if i == HOTKEYS.len() + 3 + TOGGLES.len() => "step".into(),
        None if i == HOTKEYS.len() + 4 + TOGGLES.len() => "shell".into(),
        None if i == HOTKEYS.len() + 5 + TOGGLES.len() => "file-editor".into(),
        None if i > HOTKEYS.len() + 5 + TOGGLES.len() + voice_rows::ROWS.len() + colors => format!("launch:{}", i - HOTKEYS.len() - 6 - TOGGLES.len() - voice_rows::ROWS.len() - colors),
        None if i > HOTKEYS.len() + 5 + TOGGLES.len() + voice_rows::ROWS.len() => format!("color:{}", i - HOTKEYS.len() - 6 - TOGGLES.len() - voice_rows::ROWS.len()),
        None => format!("toggle:{}", i - HOTKEYS.len() - 1),
    }
}

impl Shell {
    pub fn toggle_settings(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.settings && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.row = None;
            crate::local::refresh();
            crate::voice::look();
            ui.set_input(self.search_input, "");
            self.focus_on(ui, "", Panel { settings: true, ..Panel::default() });
        }
    }

    /// +1 or -1 when the next or previous tab hotkey was pressed.
    pub(super) fn tab_step(&self, ui: &mut Ui) -> Option<isize> {
        if shortcut(ui, self.config.key("next_tab")) {
            Some(1)
        } else if shortcut(ui, self.config.key("prev_tab")) {
            Some(-1)
        } else {
            None
        }
    }

    pub(super) fn toggled(&self, ui: &Ui, e: TrayEvent) -> bool {
        let c = &self.config;
        match e {
            TrayEvent::ReduceMotion => ui.reduced,
            TrayEvent::Notifications => c.notifications,
            TrayEvent::AlertPermission => c.alert_permission,
            TrayEvent::AlertQuestion => c.alert_question,
            TrayEvent::AlertPlan => c.alert_plan,
            TrayEvent::AlertFinished => c.alert_finished,
            TrayEvent::AlertFailed => c.alert_failed,
            TrayEvent::AlertLimit => c.alert_limit,
            TrayEvent::AlertUpdates => c.alert_updates,
            TrayEvent::AlertRunning => c.alert_running,
            TrayEvent::AlertSound => c.alert_sound,
            TrayEvent::HoverTips => c.hover_tips,
            TrayEvent::EmptyHint => c.empty_hint,
            TrayEvent::CursorTrail => c.cursor_trail,
            TrayEvent::BendSpace => c.bend_space,
            TrayEvent::BendStrands => c.bend_strands,
            TrayEvent::OpenOnSend => c.open_on_send,
            TrayEvent::LinksInPreview => c.links_in_preview,
            TrayEvent::BlinkingStars => c.blinking_stars,
            TrayEvent::Layout => c.layout == "console",
            TrayEvent::Theme => c.theme == "light",
            TrayEvent::UsageNumbers => c.usage_numbers,
            TrayEvent::UsageLetters => c.usage_letters,
            TrayEvent::UsageAlerts => c.usage_alerts,
            TrayEvent::AutoUpdate => c.auto_update,
            TrayEvent::InstallUpdates => c.install_updates,
            TrayEvent::VimKeys => c.vim,
            TrayEvent::ToolsInMessages => c.tools_in_messages,
            TrayEvent::ExpandSteps => c.expand_steps,
            TrayEvent::CostEstimate => c.cost_estimate,
            TrayEvent::StatusChannel => c.status_channel,
            TrayEvent::KeepAwake => c.keep_awake,
            TrayEvent::QuietFullscreen => c.quiet_fullscreen,
            TrayEvent::AlertSubagents => c.alert_subagents,
            TrayEvent::AlertScripted => c.alert_scripted,
            _ => crate::platform::launches_at_login(),
        }
    }

    pub fn stale_accounts(&mut self) {
        self.accounts.0 = true;
    }

    pub(super) fn refresh_accounts(&mut self) {
        if std::mem::take(&mut self.accounts.0) {
            let (slot, config) = (self.account_slot.clone(), self.config.clone());
            let load = move || *slot.lock().unwrap() = Some((crate::accounts::list(), claude_dir(&config)));
            if cfg!(test) {
                load();
            } else {
                std::thread::spawn(load);
            }
        }
        if let Some((list, dir)) = self.account_slot.lock().unwrap().take() {
            (self.accounts.1, self.config_dir) = (list, dir);
        }
    }

    pub(super) fn plan_page(&mut self, url: &str) {
        if self.repos.demo.is_some() {
            (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        } else {
            crate::platform::browse(url);
        }
    }

    pub(super) fn use_account(&mut self, name: Option<String>) {
        let name = name.filter(|n| n != crate::accounts::DEFAULT);
        let shown = name.clone().unwrap_or(crate::accounts::DEFAULT.into());
        self.config.account = name;
        self.config.save();
        // the account's plan decides which models it can pick
        self.check_cli();
        (self.notice_ok, self.notice, self.accounts.0) = (true, Some(format!("New agents use {shown}")), true);
    }

    pub(super) fn own_compaction(&mut self, now: f32) -> &compact::Own {
        if now - self.own_compact.0 > 2.0 {
            let own = match self.repos.demo {
                Some(_) => compact::Own { at: crate::config::COMPACT_AT, from: "Set in Claude Code".into() },
                None => self.config.own_compact(self.config.folder.as_deref()),
            };
            self.own_compact = (now, own);
        }
        &self.own_compact.1
    }

    pub(super) fn setting_rows(&mut self, ui: &Ui) -> SettingRows {
        let fade_row = HOTKEYS.len() + 1 + TOGGLES.len();
        let step_row = fade_row + 2;
        let shell_row = step_row + 1;
        let editor_row = shell_row + 1;
        let toggle_at = |e: TrayEvent| HOTKEYS.len() + 1 + TOGGLES.iter().position(|t| t.1 == e).unwrap_or(0);
        let [rate_row, density_row, quiet_row, theme_row, layout_row, zoom_row, privacy_row] = [TrayEvent::FrameRate, TrayEvent::StarDensity, TrayEvent::QuietHours, TrayEvent::Theme, TrayEvent::Layout, TrayEvent::Zoom, TrayEvent::Privacy].map(toggle_at);
        let voice_row = editor_row + 1;
        let colors = voice_row + voice_rows::ROWS.len();
        let color_rows = self.color_rows();
        let launch = colors + color_rows.len();
        let dirs = self.config.add_dirs.len();
        let limits = launch + LAUNCH.len() + dirs + 2;
        let away = self.remote_rows();
        let rules = self.standard_rows();
        let designs = self.design_rows();
        let vaults = self.vault_rows();
        let items = limits + 9 + away.len() + rules.len() + designs.len() + vaults.len() + extra_rows::ROWS.len();
        self.refresh_accounts();
        let known = self.accounts.1.iter().filter(|a| a.provider() == crate::accounts::CLAUDE).count();
        self.refresh_providers(ui);
        let logins = self.login_rows(known);
        let accounts_end = items + known + ACCOUNT_ADDS.len() + logins.len();
        let rings_row = accounts_end + PROVIDERS.len();
        let (switch_row, ranks) = (rings_row + 1, self.ranking());
        let (models_at, model_rows) = (switch_row + 2 + ranks.len(), self.config.model_rows());
        let servers_at = models_at + model_rows.len();
        let servers = servers_at..=servers_at + crate::local::all(&self.config.servers).len();
        let bar_rows = [TrayEvent::UsageNumbers, TrayEvent::UsageLetters].map(toggle_at);
        let scene = [TrayEvent::Layout, TrayEvent::Theme, TrayEvent::Zoom, TrayEvent::ReduceMotion, TrayEvent::FrameRate, TrayEvent::HoverTips, TrayEvent::EmptyHint, TrayEvent::CursorTrail, TrayEvent::BendSpace, TrayEvent::BendStrands, TrayEvent::BlinkingStars, TrayEvent::StarDensity].map(toggle_at);
        let visual: Vec<usize> = scene.into_iter().chain(fade_row..=step_row).chain(colors..launch).collect();
        let alerts: Vec<usize> = TOGGLES.iter().filter(|t| alert_row(t.1)).map(|t| toggle_at(t.1)).collect();
        let chat = [TrayEvent::ExpandSteps, TrayEvent::CostEstimate].map(toggle_at);
        let general = (HOTKEYS.len() + 1..voice_row).filter(|i| !bar_rows.contains(i) && !visual.contains(i) && !alerts.contains(i) && !chat.contains(i)).collect();
        let (pulls, folders, standards) = (launch + MERGE_ROW - 3, launch + LAUNCH.len(), limits + 9 + away.len());
        let agents = (launch..pulls).chain([launch + OPEN_CHROME_ROW]).chain(folders..standards).filter(|i| cfg!(windows) || *i != limits + 5).collect();
        let behaviour = (pulls..launch + MERGE_ROW + 3).chain(chat).chain((launch + MERGE_ROW + 3..folders).filter(|i| *i != launch + OPEN_CHROME_ROW)).chain(standards..items).collect();
        let providers = (accounts_end..rings_row).chain(servers).chain([rings_row]).chain(bar_rows).chain(switch_row..models_at + model_rows.len()).collect();
        let sections = [general, visual, agents, behaviour, (0..HOTKEYS.len() + 1).collect(), (items..accounts_end).collect(), providers, alerts, (voice_row..colors).collect()];
        SettingRows { fade_row, step_row, shell_row, editor_row, voice_row, rate_row, density_row, quiet_row, theme_row, layout_row, zoom_row, privacy_row, colors, color_rows, launch, dirs, limits, away, rules, designs, vaults, items, known, logins, accounts_end, rings_row, switch_row, ranks, models_at, servers_at, model_rows, sections }
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool) -> Option<Action> {
        let (size, small, row, inset) = (ui.px(14.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
        let across = ui.px(RAIL_W + S32);
        let field = Rect { x: view.x + across, w: (view.w - across).max(0.0), h: ui.px(ROW), ..view };
        let busy = p.menu.as_ref().is_some_and(|m| !m.2.closing);
        let picking = self.picker.as_ref().is_some_and(|k| !k.closing);
        let SettingRows { fade_row, step_row, shell_row, editor_row, voice_row, rate_row, density_row, quiet_row, theme_row, layout_row, zoom_row, privacy_row, colors, color_rows, launch, dirs, limits, away, rules, designs, vaults, items, known, logins, accounts_end, rings_row, switch_row, ranks, models_at, servers_at, model_rows, sections } = self.setting_rows(ui);
        let rule_at = |row| rules.iter().position(|r| *r == row).map_or(usize::MAX, |j| limits + 9 + away.len() + j);
        let (cpu_row, memory_row) = (rule_at(standard_rows::Row::Cpu), rule_at(standard_rows::Row::Memory));
        let design_at = limits + 9 + away.len() + rules.len();
        let vault_at = design_at + designs.len();
        let extra_at = vault_at + vaults.len();
        let mut edited = false;
        if let Some(j) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let name = ui.inputs[p.input].text();
                let login = j >= login_rows::ADD || j < crate::accounts::KINDS.len();
                let refused = crate::accounts::refused(&name).filter(|_| login);
                if refused.is_none() {
                    (p.adding, self.row) = (None, None);
                    ui.set_input(p.input, "");
                }
                if let Some(why) = refused {
                    (self.notice_ok, self.notice) = (false, Some(why));
                } else if let Some(k) = j.checked_sub(login_rows::ADD) {
                    return self.add_login(k, &name);
                } else {
                    match crate::accounts::KINDS.get(j).map(|kind| crate::accounts::create(kind, &name)) {
                        None => self.add_server(&name),
                        Some(Ok((name, path))) => {
                            self.use_account(Some(name));
                            if j == 0 {
                                return Some(Action::Slash(None, "login".into(), String::new()));
                            }
                            _ = crate::platform::open(&path);
                        }
                        Some(Err(e)) => (self.notice_ok, self.notice) = (false, Some(e)),
                    }
                }
            }
        }
        if p.typing.is_some() && focused && ui.key(NamedKey::Escape) {
            self.design_undo();
            p.stop_typing(ui);
        }
        let query = ui.inputs[self.search_input].text();
        if (focused && shortcut(ui, "Ctrl+F")) || (ui.input.pressed && ui.hovered(field)) {
            (p.finding, p.typing, p.adding, self.binding) = (true, None, None, None);
        }
        if focused && p.adding.is_none() && p.typing.is_none() && !busy && !picking && ui.key(NamedKey::Escape) {
            match query.is_empty() {
                true => (p.closing, self.open) = (true, false),
                false => ui.set_input(self.search_input, ""),
            }
        }
        let keyed = focused && self.binding.is_none() && p.adding.is_none() && p.typing.is_none() && !busy && !picking;
        let mut tab = None;
        for (i, hotkey) in TAB_KEYS.iter().take(SETTINGS_TABS.len()).enumerate() {
            if focused && shortcut(ui, self.config.key(hotkey)) {
                tab = Some(i);
            }
        }
        if let Some(step) = focused.then(|| self.tab_step(ui)).flatten() {
            tab = Some(cycle(self.settings_tab, step, SETTINGS_TABS.len()));
        }
        if let Some(i) = tab {
            (self.settings_tab, self.row, p.scroll) = (i, None, Scroll::default());
            p.stop_typing(ui);
            ui.set_input(self.search_input, "");
        }
        let pill = self.settings_pill.toward(self.settings_tab as f32, ui.motion_dt());
        let q = query.trim().to_lowercase();
        let searching = !q.is_empty();
        let top = field.h + ui.px(S12);
        let body = Rect { y: view.y + top, h: (view.h - top).max(0.0), ..view };
        let side = Rect { w: ui.px(RAIL_W), ..view };
        let keys = TAB_KEYS.iter().map(|k| format!(", {}", self.config.key(k))).chain(std::iter::repeat(String::new()));
        let stops: Vec<RailRow> = SETTINGS_TABS.iter().zip(SETTINGS_ICONS).zip(keys).map(|((name, icon), k)| RailRow { icon, name: name.to_string(), tag: String::new(), key: format!("settings-tab:{name}"), tip: format!("{name}{k}") }).collect();
        let alpha = ui.alpha;
        ui.alpha *= if searching { 0.5 } else { 1.0 };
        let step = rail_fit(ui, side.h, stops.len());
        if let Some(i) = rail(ui, &stops, if searching { usize::MAX } else { self.settings_tab }, pill, (side.y, step), side) {
            (self.settings_tab, self.row, p.scroll) = (i, None, Scroll::default());
            p.stop_typing(ui);
            ui.set_input(self.search_input, "");
        }
        ui.alpha = alpha;
        let x = field.x - inset;
        let wide = Rect { x, w: body.x + body.w + inset - x, ..body };
        let view = Rect { w: wide.w.min(ui.px(CONTENT_W) + inset * 2.0), ..wide };
        let rows: Vec<usize> = match searching {
            true => sections.iter().flatten().copied().filter(|&i| self.setting_words(i, [colors, launch, items], &color_rows, &logins, &model_rows).replace('\t', " ").to_lowercase().contains(&q)).collect(),
            false => sections[self.settings_tab].clone(),
        };
        let over_picker = self.picker.as_ref().is_some_and(|k| ui.input.cursor.is_some_and(|c| k.rect.contains(c)));
        let (name_h, apart) = (ui.px(S24), ui.px(S16));
        let heads: Vec<Option<&str>> = rows.iter().map(|&i| subheading(i, fade_row, colors, [launch, limits, limits + 9 + away.len()], [accounts_end, rings_row, switch_row, models_at, servers_at]).or_else(|| design_rows::head(*designs.get(i.checked_sub(design_at)?)?, false)).or_else(|| (i == vault_at).then_some(vault_rows::HEADING)).or_else(|| (i == extra_at).then_some(extra_rows::HEADING)).or_else(|| if i == items && logins.len() > 1 { Some("Claude") } else { self.login_head(&logins, i.checked_sub(items + known + ACCOUNT_ADDS.len())?) }).filter(|_| !searching)).collect();
        let mut tall = 0.0;
        let head_h: Vec<f32> = heads.iter().enumerate().map(|(k, h)| h.map_or(0.0, |_| name_h + if k > 0 { apart } else { 0.0 })).collect();
        let deep = |ui: &Ui, i: usize| i.checked_sub(design_at).and_then(|j| designs.get(j)).map_or(row, |d| design_rows::tall(ui, *d));
        let heights: Vec<f32> = rows.iter().map(|&i| deep(ui, i)).collect();
        let tops: Vec<f32> = head_h.iter().zip(&heights).map(|(h, own)| (tall += h + own, tall - own).1).collect();
        let top_of = |k: usize| tops[k];
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 && !rows.is_empty() {
            let k = self.row.and_then(|r| rows.iter().position(|&x| x == r)).map_or(0, |k| (k as i32 + step).clamp(0, rows.len() as i32 - 1) as usize);
            self.row = Some(rows[k]);
            p.scroll.target = p.scroll.target.clamp((top_of(k) + heights[k] - view.h).min(top_of(k) - head_h[k]), top_of(k) - head_h[k]);
        }
        if let Some(k) = p.typing.filter(|_| focused && !ui.input.keys.is_empty()).and_then(|t| rows.iter().position(|&x| x == t)) {
            p.scroll.target = p.scroll.target.clamp((top_of(k) + heights[k] - view.h).min(top_of(k) - head_h[k]), top_of(k) - head_h[k]);
        }
        let space = keyed && !p.finding && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let y0 = ui.scroll_top(&mut p.scroll, wide, tall.max(row) + inset);
        if rows.is_empty() {
            ui.text_in("No settings match", Rect::new(view.x + inset, y0, view.w - inset * 2.0, row), size, DIM, Font::Text, Some(view));
        }
        let col = SETTINGS_TABS.iter().map(|t| ui.measure(t, small, Font::Text)).fold(0.0, f32::max) + ui.px(12.0);
        let mut action = None;
        let mut anchored = false;
        for (k, &i) in rows.iter().enumerate() {
            let r = Rect::new(view.x, y0 + top_of(k), view.w, heights[k]);
            let head = Rect::new(r.x + inset, r.y - name_h, r.w - inset * 2.0, name_h);
            if let Some(name) = heads[k].filter(|_| head.intersect(&view).h >= 1.0) {
                ui.text_in(name, head, ui.px(11.0), DIM, Font::Tag, Some(view));
                ui.describe(format!("heading:{name}"), Role::Label, name, head.intersect(&view));
            }
            let shown = r.intersect(&view);
            if shown.h < 1.0 && (p.typing != Some(i) || !(design_at..design_at + designs.len()).contains(&i)) {
                continue;
            }
            let hit = ui.clicked(shown) && !over_picker && (!busy || p.menu.as_ref().is_some_and(|m| m.0 == i));
            let picked = hit || (activate && self.row == Some(i));
            if hit {
                self.row = None;
            }
            let mut label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            if searching {
                let t = sections.iter().position(|s| s.contains(&i)).unwrap_or(0);
                ui.text_in(SETTINGS_TABS[t], label, small, DIM, Font::Text, Some(view));
                (label.x, label.w) = (label.x + col, label.w - col);
            }
            let node = ui.access.len();
            if let Some(&(id, name, _)) = HOTKEYS.get(i) {
                let capturing = self.binding == Some(id);
                let chord = self.config.key(id).to_string();
                if ui.hovered(shown) || capturing {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some(f) = self.flash.filter(|f| f.0 == id) {
                    ui.fill(shown, ui.px(ROUND), veil(super::super::MARKED, super::super::MARKED[3] * f.1));
                }
                let cap = if capturing { "Press keys" } else { chord.as_str() };
                let cw = ui.measure(cap, small, Font::Text) + ui.px(16.0);
                let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                ui.text_in(cap, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                row_name(ui, name, label, key.x, TEXT, view);
                if !capturing {
                    ui.hint(shown, "Click, then press the new keys");
                }
                ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name}, {chord}"), shown);
                ui.access[node].value = capturing.then(|| "press keys".into());
                if picked {
                    self.binding = if capturing { None } else { Some(id) };
                }
            } else if i == HOTKEYS.len() {
                let changed = !self.config.hotkeys.is_empty();
                if changed && ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                row_name(ui, "Restore default hotkeys", label, f32::INFINITY, if changed { TEXT } else { DIM }, view);
                ui.describe(item_key(i, color_rows.len()), Role::Button, if changed { "Restore default hotkeys" } else { "Hotkeys are at their defaults" }, shown);
                if picked && changed {
                    self.config.hotkeys.clear();
                    self.config.save();
                }
            } else if let Some(which) = [fade_row, fade_row + 1, limits, limits + 1, limits + 2, quiet_row, limits + 6, zoom_row, cpu_row, memory_row, limits + 3, limits + 4, limits + 5].iter().position(|&x| x == i) {
                let [name, tip] = NUMBERS[which];
                let c = &self.config;
                let (n, zero, unit) = [(c.fade_minutes.into(), "Never", " min"), (c.max_strands.into(), "No limit", ""), (c.max_turns.into(), "No limit", " turns"), (c.max_budget.into(), "No cap", " USD"), (0.0, "None", ""), (0.0, "Off", ""), (c.run_size.into(), "No limit", " agents"), (f64::from(c.zoom), "", "%"), (c.idle_cpu, "Measure only", "%"), (c.idle_memory, "Measure only", " MB"), (c.heavy_places.into(), "", ""), (c.idle_end.into(), "Never", " min"), (c.cpu_limit.into(), "No limit", "%")][which];
                let (words, hours, target) = (which == 4 || which == 5, which == 5, which == 8 || which == 9);
                if ui.hovered(shown) || p.typing == Some(i) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let said = if hours { self.config.quiet_hours.clone() } else { self.config.append_prompt.clone() };
                let value = match (words && !said.is_empty(), n) {
                    (true, _) => ui.fit(&said, small, Font::Text, label.w * 0.5),
                    (false, n) => ui.counted(&format!("setting:{which}"), [n], |[n]| if n == 0.0 { zero.to_string() } else { format!("{}{unit}", (n * 100.0).round() / 100.0) }),
                };
                let w = match p.typing == Some(i) {
                    true if hours => ui.px(110.0),
                    true if words => (label.w * 0.62).round(),
                    true => ui.px(84.0),
                    false => ui.measure(&value, small, Font::Text) + ui.px(16.0),
                };
                let key = Rect::new(label.x + label.w - w, r.y + ui.px(S4), w, row - ui.px(S8));
                let named = row_name(ui, name, label, key.x, TEXT, view);
                if i == zoom_row && !self.console() {
                    row_note(ui, CONSOLE_ONLY, named, key.x, label, view);
                }
                if p.typing == Some(i) {
                    let enter = focused && ui.key(NamedKey::Enter);
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                    let h = (small * LINE).round();
                    let field = Rect::new(key.x + ui.px(8.0), key.y + ((key.h - h) * 0.5).round(), w - ui.px(16.0), h);
                    if focused {
                        ui.input_field(p.input, field, small);
                    } else {
                        ui.input_text(p.input, field, small);
                    }
                    let typed = ui.inputs[p.input].text();
                    let digits: String = if words { typed.clone() } else if target { typed.chars().filter(|c| c.is_ascii_digit() || ".,".contains(*c)).take(8).collect() } else { typed.chars().filter(char::is_ascii_digit).take(6).collect() };
                    if digits != typed {
                        ui.set_input(p.input, &digits);
                    }
                    if digits.is_empty() {
                        ui.text_in(&if hours { "22-7".to_string() } else if words { "Text to add".to_string() } else { n.to_string() }, Rect { x: field.x + ui.caret_room(), ..field }, small, DIM, Font::Text, Some(view));
                    }
                    ui.describe("number-field", Role::TextInput, format!("{name}, {tip}, Enter saves, Esc cancels"), shown);
                    ui.access[node].value = Some(digits.clone());
                    if enter && digits.is_empty() && !words {
                        p.typing = None;
                    } else if enter && hours && !digits.trim().is_empty() && crate::toast::hours(&digits).is_none() {
                        (self.notice_ok, self.notice) = (false, Some("Type quiet hours like 22-7 or 22:30-07:00".into()));
                    } else if enter && target && crate::standards::target(&digits, which == 9).is_none() {
                        (self.notice_ok, self.notice) = (false, Some("Type a number like 2 or 0.3".into()));
                    } else if enter {
                        let n = digits.parse().unwrap_or(0);
                        let aim = crate::standards::target(&digits, which == 9).unwrap_or(0.0);
                        match which {
                            0 => {
                                self.config.fade_minutes = n;
                                crate::agents::set_fade_minutes(n);
                            }
                            1 => {
                                self.config.max_strands = n;
                                crate::scene::live::set_max_strands(n);
                            }
                            2 => self.config.max_turns = n,
                            3 => self.config.max_budget = n,
                            4 => self.config.append_prompt = digits.trim().to_string(),
                            6 => self.config.run_size = n,
                            7 => self.set_zoom(n.into()),
                            8 => self.config.idle_cpu = aim.min(100.0),
                            9 => self.config.idle_memory = aim,
                            10 => self.config.heavy_places = n.max(1),
                            11 => self.config.idle_end = n,
                            12 => {
                                self.config.cpu_limit = n.min(100);
                                crate::platform::limit_cpu(self.config.cpu_limit);
                            }
                            _ => {
                                self.config.quiet_hours = crate::toast::hours(&digits).map(|(a, b)| format!("{:02}:{:02}-{:02}:{:02}", a / 60, a % 60, b / 60, b % 60)).unwrap_or_default();
                                crate::platform::set_quiet(&self.config.quiet_hours);
                            }
                        }
                        self.config.save();
                        p.typing = None;
                        ui.set_input(p.input, "");
                    } else if ui.input.pressed && !ui.hovered(shown) {
                        p.typing = None;
                        ui.set_input(p.input, "");
                    }
                } else {
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                    ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, tip);
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name} {value}, click to type a new value"), shown);
                    if picked {
                        p.typing = Some(i);
                        ui.set_input(p.input, if words { &said } else { "" });
                    }
                }
            } else if i == limits + 7 {
                let [name, tip] = AUTO_ULTRA_ROW;
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let track = switch_track(ui, label.x + label.w, r);
                row_name(ui, name, label, track.x, TEXT, view);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, self.config.auto_ultracode, super::super::KEY);
                }
                ui.hint(shown, tip);
                ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                ui.access[node].value = Some(if self.config.auto_ultracode { "on" } else { "off" }.into());
                if picked {
                    self.config.auto_ultracode ^= true;
                    self.config.save();
                }
            } else if i == limits + 8 {
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let names: Vec<_> = self.config.remotes.iter().map(|h| privacy::server(&h.name)).collect();
                let value = if names.is_empty() { "None".to_string() } else { ui.fit(&names.join(", "), small, Font::Text, label.w * 0.5) };
                let cw = ui.measure(&value, small, Font::Text) + ui.px(16.0);
                let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                row_name(ui, "Remotes", label, key.x, TEXT, view);
                ui.hint(shown, "SSH machines and WSL distros agents can run on");
                ui.describe("settings-remotes", Role::Button, format!("Remotes {value}, click to add or change them"), shown);
                self.want_remotes |= picked;
            } else if let Some(&which) = i.checked_sub(limits + 9).and_then(|j| away.get(j)) {
                action = self.remote_row(ui, p, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored }).or(action);
            } else if let Some(&which) = i.checked_sub(limits + 9 + away.len()).and_then(|j| rules.get(j)) {
                self.standard_row(ui, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored });
            } else if let Some(&which) = i.checked_sub(design_at).and_then(|j| designs.get(j)) {
                self.design_row(ui, p, which, design_rows::Cell { who: None, i, label, r, shown, view, picked, focused });
            } else if let Some(which) = i.checked_sub(vault_at).and_then(|j| vaults.get(j)) {
                action = self.vault_row(ui, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored }).or(action);
            } else if let Some(&which) = i.checked_sub(extra_at).and_then(|j| extra_rows::ROWS.get(j)) {
                action = self.extra_row(ui, p, which, focused, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored }).or(action);
            } else if i == step_row || i == rate_row || i == density_row || i == shell_row || i == editor_row || i == theme_row || i == layout_row || i == privacy_row {
                let (head, list, now): ([&str; 2], &Choices, &str) = if i == step_row { (STEP_ROW, STEP_TEXTS, &self.config.step_text) } else if i == shell_row { (SHELL_ROW, crate::term::shells(), crate::term::chosen(&self.config.terminal_shell)) } else if i == editor_row { (EDITOR_ROW, editor::editors(), editor::chosen(&self.config.file_editor)) } else if i == density_row { (DENSITY_ROW, &crate::config::STAR_DENSITIES, &self.config.star_density) } else if i == privacy_row { (privacy_ui::ROW, privacy::MODES, &self.config.privacy) } else if i == theme_row { (THEME_ROW, &crate::config::THEMES, &self.config.theme) } else if i == layout_row { (LAYOUT_ROW, &crate::config::LAYOUTS, &self.config.layout) } else { (RATE_ROW, &crate::config::FRAME_RATES, &self.config.frame_rate) };
                let at = list.iter().position(|c| c.1 == now).unwrap_or(0);
                if ui.hovered(shown) || busy {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let anchor = choice_chip(ui, list[at].0, label, r, view);
                let named = row_name(ui, head[0], label, anchor.x, TEXT, view);
                if i == theme_row && !self.console() {
                    row_note(ui, CONSOLE_ONLY, named, anchor.x, label, view);
                }
                if i == privacy_row && now == privacy::SHARING {
                    row_note(ui, privacy_ui::SEES, named, anchor.x, label, view);
                }
                if !busy {
                    ui.hint(shown, if i == privacy_row { privacy_ui::tip(now) } else { head[1] });
                }
                ui.describe(item_key(i, color_rows.len()), Role::ComboBox, head[0], shown);
                ui.access[node].value = Some(list[at].0.into());
                if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                    (m.1, anchored) = (anchor, true);
                }
                if picked {
                    match &mut p.menu {
                        Some(m) if busy => m.2.closing = true,
                        _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                    }
                }
            } else if let Some(which) = i.checked_sub(voice_row).filter(|&w| w < voice_rows::ROWS.len()) {
                self.voice_row(ui, p, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored });
            } else if i == rings_row {
                let at = RINGS.iter().position(|c| c.1 == self.config.usage_rings).unwrap_or(0);
                if ui.hovered(shown) || busy {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let anchor = choice_chip(ui, RINGS[at].0, label, r, view);
                row_name(ui, RINGS_ROW[0], label, anchor.x, TEXT, view);
                if !busy {
                    ui.hint(shown, RINGS_ROW[1]);
                }
                ui.describe("settings-rings", Role::ComboBox, format!("{}. {}", RINGS_ROW[0], RINGS_ROW[1]), shown);
                ui.access[node].value = Some(RINGS[at].0.into());
                if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                    (m.1, anchored) = (anchor, true);
                }
                if picked {
                    match &mut p.menu {
                        Some(m) if busy => m.2.closing = true,
                        _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                    }
                }
            } else if (switch_row..models_at).contains(&i) {
                self.limit_row(ui, i - switch_row, &ranks, label, r, view, hit, picked);
            } else if i >= servers_at {
                self.local_row(ui, p, i - servers_at, (i, label, r, shown, view), (focused, hit, picked));
            } else if i >= models_at {
                let renaming = p.typing == Some(i);
                if ui.hovered(shown) || renaming {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some((name, id, on)) = model_rows.get(i - models_at).cloned() {
                    if renaming {
                        let enter = focused && ui.key(NamedKey::Enter);
                        let h = (size * LINE).round();
                        let field = Rect::new(label.x, r.y + ((row - h) * 0.5).round(), label.w, h);
                        if focused {
                            ui.input_field(p.input, field, size);
                        } else {
                            ui.input_text(p.input, field, size);
                        }
                        let typed = ui.inputs[p.input].text();
                        ui.describe("model-field", Role::TextInput, format!("Name for {name}, Enter saves, Esc cancels"), shown);
                        ui.access[node].value = Some(ui.spoken(p.input));
                        if enter {
                            if !typed.trim().is_empty() {
                                self.config.rename_model(&id, typed.trim());
                                edited = true;
                            }
                            p.typing = None;
                            ui.set_input(p.input, "");
                        } else if ui.input.pressed && !ui.hovered(shown) {
                            p.typing = None;
                            ui.set_input(p.input, "");
                        }
                    } else {
                        row_name(ui, &name, label, label.x + label.w - ui.px(30.0 + S8 + 48.0), if on { TEXT } else { DIM }, view);
                        ui.describe(format!("model:{id}"), Role::Button, format!("{name}, click to rename"), shown);
                        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                        let (tw, th, side) = (ui.px(30.0), ui.px(16.0), ui.px(24.0));
                        let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                        if track.within(&view) {
                            ui.switch(&format!("switch:model:{id}"), track, on, super::super::KEY);
                        }
                        let zone = Rect::new(track.x - ui.px(4.0), r.y, tw + ui.px(4.0) + inset, row).intersect(&view);
                        let on_switch = ui.hovered(zone);
                        let last = on && model_rows.iter().filter(|m| m.2).count() < 2;
                        let tip = if last { "The model list keeps at least one model" } else if on { "Take it off the model list" } else { "Put it on the model list" };
                        ui.describe(format!("model-switch:{id}"), Role::CheckBox, format!("{name} in the model list"), zone);
                        let far = ui.input.mods.shift_key();
                        let mut over = None;
                        for (k, up) in [(2.0, true), (1.0, false)] {
                            let zone = Rect::new(track.x - ui.px(8.0) - side * k, r.y + ((row - side) * 0.5).round(), side, side);
                            let lit = ui.hovered(zone.intersect(&view));
                            if zone.within(&view) {
                                ui.button(zone);
                            }
                            let icon = match (up, far && lit) {
                                (true, false) => CHEVRON_UP,
                                (false, false) => CHEVRON_DOWN,
                                (true, true) => TO_TOP,
                                (false, true) => TO_BOTTOM,
                            };
                            let w = ui.measure(icon, small, Font::Icon);
                            ui.text_in(icon, Rect { x: zone.x + ((side - w) * 0.5).round(), y: r.y, h: row, ..zone }, small, if lit { TEXT } else { DIM }, Font::Icon, Some(view));
                            let what = match (up, far) {
                                (true, false) => "Move up (hold Shift to move it to the top)",
                                (false, false) => "Move down (hold Shift to move it to the bottom)",
                                (true, true) => "Move to the top",
                                (false, true) => "Move to the bottom",
                            };
                            ui.describe(format!("model-{}:{id}", if up { "up" } else { "down" }), Role::Button, format!("{name}: {what}"), zone.intersect(&view));
                            if lit {
                                over = Some((up, what));
                            }
                        }
                        ui.hint(shown, over.map_or(if on_switch { tip } else { "Click to rename" }, |o| o.1));
                        match (over, on_switch) {
                            (Some((up, _)), _) if hit => self.config.move_model(&id, up, far),
                            (None, true) if hit => self.config.toggle_model(&id),
                            (None, false) if picked => {
                                p.typing = Some(i);
                                let stored = self.config.models.iter().find(|m| m.0 == id).map_or(name.clone(), |m| m.1.clone());
                                ui.set_input(p.input, &stored);
                            }
                            _ => {}
                        }
                        edited |= hit && (over.is_some() || on_switch);
                    }
                }
            } else if i >= accounts_end {
                let (k, provider) = (i - accounts_end, &PROVIDERS[i - accounts_end]);
                let (installed, on) = (self.clis.1[k], self.config.providers.iter().any(|x| x == provider.id));
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let cw = if installed { ui.px(30.0) } else { ui.measure("Download", small, Font::Text) + ui.px(16.0) };
                row_name(ui, provider.name, label, label.x + label.w - cw, TEXT, view);
                let state = if !installed {
                    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                    ui.text_in("Download", Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &format!("{} is not installed. Click to get it: {}", provider.cmd, provider.install));
                    "not installed"
                } else {
                    let (tw, th) = (ui.px(30.0), ui.px(16.0));
                    let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                    if track.within(&view) {
                        ui.switch(&format!("switch:{}", provider.id), track, on, super::super::KEY);
                    }
                    ui.hint(shown, &format!("{} its models {} the model list", if on { "Take" } else { "Add" }, if on { "off" } else { "to" }));
                    if on { "on" } else { "off" }
                };
                ui.describe(format!("provider:{}", provider.id), Role::CheckBox, provider.name, shown);
                ui.access[node].value = Some(state.into());
                if picked {
                    action = Some(Action::Provider(provider.id));
                }
            } else if i >= items {
                let k = i - items;
                if ui.hovered(shown) || k.checked_sub(known).is_some_and(|j| p.adding == Some(j)) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some(a) = self.accounts.1.get(k).filter(|_| k < known).cloned() {
                    let current = self.config.account.as_deref().filter(|n| self.accounts.1.iter().any(|x| x.name == *n)).unwrap_or(crate::accounts::DEFAULT);
                    let active = current == a.name;
                    let own = a.kind == "Subscription" || a.kind == crate::accounts::KINDS[0];
                    let said = crate::setup::lock(&self.setup).plan.clone().filter(|_| active);
                    let (words, signed) = login_rows::claude_words(said, self.login_state(&a.key()).unwrap_or_default());
                    let chip = if own { words } else { a.kind.clone() };
                    let sign = (own && !signed).then(|| (format!("signin:{}", a.key()), "Opens Claude's sign-in".to_string()));
                    let line = login_rows::Line { name: &a.name, chip: &chip, sign, active, removable: k > 0, whose: "agents" };
                    match self.account_row(ui, line, item_key(i, color_rows.len()), (label, r, view), (hit, picked)) {
                        login_rows::Did::Remove => {
                            crate::accounts::remove(&a.name);
                            if active {
                                self.use_account(None);
                            }
                            self.accounts.0 = true;
                        }
                        login_rows::Did::Use => self.use_account(Some(a.name.clone())),
                        login_rows::Did::Sign => {
                            self.use_account(Some(a.name.clone()));
                            action = Some(Action::Slash(None, "login".into(), String::new()));
                        }
                        login_rows::Did::Nothing => {}
                    }
                } else if let Some(&(text, tip)) = ACCOUNT_ADDS.get(k - known) {
                    let j = k - known;
                    if p.adding == Some(j) {
                        let h = (size * LINE).round();
                        let field = Rect::new(label.x, r.y + ((row - h) * 0.5).round(), label.w, h);
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                        let typed = ui.inputs[p.input].text();
                        if typed.is_empty() {
                            ui.text_in(["Name for this login", "", "Name for this Bedrock profile", "Name for this Vertex profile"][j], Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(view));
                        }
                        ui.describe("account-field", Role::TextInput, format!("{}, Enter adds it, Esc cancels", text.trim_end_matches('…')), shown);
                        ui.access[node].value = Some(ui.spoken(p.input));
                        if focused {
                            ui.input_field(p.input, field, size);
                        } else {
                            ui.input_text(p.input, field, size);
                        }
                    } else {
                        if text == CHANGE_PLAN {
                            row_name(ui, text, label, f32::INFINITY, TEXT, view);
                        } else {
                            add_row(ui, text, text, label, r, view);
                        }
                        ui.hint(shown, tip);
                        ui.describe(item_key(i, color_rows.len()), Role::Button, text.trim_end_matches('…'), shown);
                        if picked && text == CHANGE_PLAN {
                            self.plan_page(PLAN_PAGE);
                        } else if picked && j == 1 {
                            let out = self.prompted.clone();
                            std::thread::spawn(move || *out.lock().unwrap() = Some(crate::accounts::prompt_api_key()));
                        } else if picked {
                            (p.adding, self.row) = (Some(j), Some(i));
                            ui.set_input(p.input, "");
                        }
                    }
                } else if let Some(&at) = logins.get(k - known - ACCOUNT_ADDS.len()) {
                    action = self.login_row(ui, p, at, (i, label, r, view), (focused, hit, picked)).or(action);
                }
            } else if i >= launch {
                let k = i - launch;
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if k == MERGE_ROW {
                    let (methods, (name, tip)) = (crate::pr::METHODS, LAUNCH[k]);
                    let at = methods.iter().position(|m| m.1 == self.config.merge_method).unwrap_or(0);
                    let anchor = choice_chip(ui, methods[at].0, label, r, view);
                    row_name(ui, name, label, anchor.x, TEXT, view);
                    if !busy {
                        ui.hint(shown, tip);
                    }
                    ui.describe(item_key(i, color_rows.len()), Role::ComboBox, name, shown);
                    ui.access[node].value = Some(methods[at].0.into());
                    if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                        (m.1, anchored) = (anchor, true);
                    }
                    if picked {
                        match &mut p.menu {
                            Some(m) if busy => m.2.closing = true,
                            _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                        }
                    }
                } else if let Some(&(name, tip)) = LAUNCH.get(k) {
                    let (mut tip, own) = (Cow::Borrowed(tip), self.own_compaction(ui.time).clone());
                    let c = &self.config;
                    let on = [c.thinking, c.worktree, c.wide_context, c.catch_up, c.chrome, c.auto_fix, c.auto_merge, c.auto_comments, false, c.suggestions, c.calls, c.shared_memory, c.unified_instructions, c.share, c.continue_on_reset, c.compact_early.unwrap_or(own.early()), c.artifacts, c.computer, c.timeline, c.estimates, c.lessons, c.accept_lessons, c.open_chrome][k];
                    let track = switch_track(ui, label.x + label.w, r);
                    let mut until = track.x;
                    if k == COMPACT_ROW {
                        let said = own.said();
                        tip = match c.compact_early {
                            None => format!("{said}, which Nova follows until you click; Claude Code's own files are never changed. {tip}"),
                            Some(_) => format!("Set in Nova, over Claude Code's own setting ({said}). {tip}"),
                        }.into();
                        let from = if c.compact_early.is_some() { "Set in Nova" } else { said.as_str() };
                        let from = ui.fit(from, small, Font::Text, label.w * 0.5);
                        let w = ui.measure(&from, small, Font::Text);
                        until = track.x - w - ui.px(S12);
                        ui.text_in(&from, Rect { x: until, ..label }, small, DIM, Font::Text, Some(view));
                    }
                    row_name(ui, name, label, until, TEXT, view);
                    if track.within(&view) {
                        ui.switch(&format!("switch:{name}"), track, on, super::super::KEY);
                    }
                    ui.hint(shown, &tip);
                    ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                    ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                    if picked && k == LESSONS_ROW {
                        self.switch_lessons();
                    } else if picked {
                        let c = &mut self.config;
                        match k {
                            0 => c.thinking ^= true,
                            1 => c.worktree ^= true,
                            2 => c.wide_context ^= true,
                            3 => c.catch_up ^= true,
                            4 => c.chrome ^= true,
                            5 => c.auto_fix ^= true,
                            6 => c.auto_merge ^= true,
                            7 => c.auto_comments ^= true,
                            9 => c.suggestions ^= true,
                            10 => c.calls ^= true,
                            11 => c.shared_memory ^= true,
                            12 => c.unified_instructions ^= true,
                            13 => c.share ^= true,
                            14 => c.continue_on_reset ^= true,
                            COMPACT_ROW => c.toggle_compact(own.early()),
                            16 => c.artifacts ^= true,
                            17 => c.computer ^= true,
                            18 => c.timeline ^= true,
                            21 => c.accept_lessons ^= true,
                            OPEN_CHROME_ROW => c.open_chrome ^= true,
                            _ => c.estimates ^= true,
                        }
                        c.save();
                    }
                } else if let Some(dir) = self.config.add_dirs.get(k - LAUNCH.len()).cloned() {
                    let path = privacy::place(&dir);
                    let fitted = ui.fit(&path, size, Font::Text, label.w - ui.px(24.0));
                    ui.text_in(&fitted, label, size, TEXT, Font::Text, Some(view));
                    let w = ui.measure(CROSS, small, Font::Icon);
                    ui.text_in(CROSS, Rect { x: label.x + label.w - w, ..label }, small, DIM, Font::Icon, Some(view));
                    ui.hint(shown, &if fitted == path { "Click to stop giving new agents this folder".into() } else { format!("{path}. Click to stop giving new agents this folder") });
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("Remove extra folder {path}"), shown);
                    if picked {
                        self.config.add_dirs.retain(|d| *d != dir);
                        self.config.save();
                        self.removed(format!("Removed the extra folder {path}"), Undo::Folder(k - LAUNCH.len(), dir));
                    }
                } else if k == LAUNCH.len() + dirs {
                    row_name(ui, "Add a folder agents can use…", label, f32::INFINITY, TEXT, view);
                    ui.hint(shown, "New agents get this folder with --add-dir");
                    ui.describe(item_key(i, color_rows.len()), Role::Button, "Add a folder agents can use", shown);
                    if picked {
                        action = Some(Action::AddDir);
                    }
                } else {
                    if ui.time - self.env_seen.0 > 2.0 {
                        self.env_seen = (ui.time, crate::config::launch_env().len());
                    }
                    let value = format!("{} set", self.env_seen.1);
                    let cw = ui.measure(&value, small, Font::Text) + ui.px(16.0);
                    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::super::KEY);
                    ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    row_name(ui, "Environment variables", label, key.x, TEXT, view);
                    ui.hint(shown, "Opens env.txt: one KEY=value per line for every new agent");
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("Environment variables, {value}"), shown);
                    if let Some(path) = crate::config::env_path().filter(|_| picked) {
                        if !path.exists() {
                            _ = path.parent().map(std::fs::create_dir_all);
                            _ = std::fs::write(&path, ENV_FILE_HEAD);
                        }
                        self.env_seen.0 = f32::MIN;
                        _ = crate::platform::open(&path);
                    }
                }
            } else if i >= colors {
                let f = i - colors;
                let (key, name) = color_rows[f].clone();
                let (default, now) = (family_rgb(&key), model_rgb(&key));
                let tint = |rgb: u32| crate::scene::srgb(rgb).extend(1.0).to_array();
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let (dot, d, step) = (ui.px(10.0), ui.px(12.0), ui.px(20.0));
                let fitted = ui.fit(&name, size, Font::Text, label.w - step * (PALETTE.len() + 1) as f32 - dot - ui.px(S24));
                let w = ui.text_in(&fitted, label, size, TEXT, Font::Text, Some(view));
                let at = Rect::new(label.x + w + ui.px(8.0), r.y + ((row - dot) * 0.5).round(), dot, dot);
                if at.within(&view) {
                    ui.swatch(at, tint(now));
                }
                let x0 = label.x + label.w - step * (PALETTE.len() + 1) as f32 + step - d;
                let mut over = None;
                for (j, &(cname, c)) in PALETTE.iter().enumerate() {
                    let cell = Rect::new(x0 + j as f32 * step - (step - d) * 0.5, r.y, step, row).intersect(&view);
                    let sw = Rect::new(x0 + j as f32 * step, r.y + ((row - d) * 0.5).round(), d, d);
                    if sw.intersect(&view) != sw {
                        continue;
                    }
                    ui.swatch(sw, tint(c));
                    if c == now {
                        let g = ui.px(3.0);
                        ui.ring(Rect::new(sw.x - g, sw.y - g, d + g * 2.0, d + g * 2.0), d);
                    }
                    let tip = if c == default { format!("{cname}, the default") } else { cname.to_string() };
                    ui.hint(cell, &tip);
                    let n = ui.access.len();
                    ui.describe(format!("color:{f}:{j}"), Role::RadioButton, format!("{name} {tip}"), cell);
                    ui.access[n].value = Some(if c == now { "chosen" } else { "not chosen" }.into());
                    over = over.or(ui.hovered(cell).then_some(j));
                }
                let any = PALETTE.len();
                let cell = Rect::new(x0 + any as f32 * step - (step - d) * 0.5, r.y, step, row);
                let sw = Rect::new(x0 + any as f32 * step, r.y + ((row - d) * 0.5).round(), d, d);
                if sw.within(&view) {
                    if PALETTE.iter().any(|p| p.1 == now) {
                        ui.spectrum(sw, d, None);
                    } else {
                        ui.swatch(sw, tint(now));
                        let g = ui.px(3.0);
                        ui.ring(Rect::new(sw.x - g, sw.y - g, d + g * 2.0, d + g * 2.0), d);
                    }
                    ui.hint(cell, "Any colour");
                    ui.describe(format!("color:{f}:any"), Role::Button, format!("{name}, pick any colour"), cell);
                    over = over.or(ui.hovered(cell).then_some(any));
                    if let Some(k) = self.picker.as_mut().filter(|k| k.key == key) {
                        (k.anchor, k.seen) = (cell, true);
                    }
                }
                if over.is_none() {
                    ui.hint(shown, "Click a swatch; strands already in the scene change too");
                }
                let current = PALETTE.iter().find(|p| p.1 == now).map_or("custom", |p| p.0);
                ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name}, {current}, Enter picks the next colour"), shown);
                let chosen = if hit { over } else if picked { Some(PALETTE.iter().position(|p| p.1 == now).map_or(0, |j| (j + 1) % PALETTE.len())) } else { None };
                if chosen == Some(any) {
                    self.picker = match self.picker.take() {
                        Some(k) if k.key == key && !k.closing => Some(Picker { closing: true, ..k }),
                        _ => Some(Picker { key: key.clone(), name: name.clone(), hsv: to_hsv(now), start: now, anchor: cell, seen: true, ..Picker::default() }),
                    };
                } else if let Some(c) = chosen.map(|j| PALETTE[j].1) {
                    self.set_strand_color(&key, c);
                    self.config.save();
                    if let Some(k) = self.picker.as_mut().filter(|k| k.key == key) {
                        k.hsv = to_hsv(c);
                    }
                }
            } else {
                let (name, event) = TOGGLES[i - HOTKEYS.len() - 1];
                let on = self.toggled(ui, event);
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let muted = !self.config.notifications && alert_kind(event);
                let track = switch_track(ui, label.x + label.w, r);
                row_name(ui, name, label, track.x, if muted { DIM } else { TEXT }, view);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, on, super::super::KEY);
                }
                if muted {
                    ui.hint(shown, "Notifications are off, so this one does not show either");
                }
                if event == TrayEvent::StatusChannel {
                    ui.hint(shown, CHANNEL_ROW[1]);
                }
                ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                if picked {
                    action = Some(Action::Tray(event));
                }
            }
            if focused && self.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        if edited {
            self.config.save();
            set_models(self.config.picks());
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        let chooser = p.menu.as_ref().and_then(|m| away.get(m.0.checked_sub(limits + 9)?)).copied();
        if let Some((which, items)) = chooser.and_then(|w| Some((w, self.remote_choices(w)?))) {
            if let Some((c, anchor, mut menu)) = p.menu.take() {
                let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or(i), ui.px(13.0), Font::Text)).fold(0.0, f32::max);
                let picked = ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items);
                let left = !focused || !anchored || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row));
                menu.closing |= picked.is_some() || left;
                if let Some(k) = picked {
                    action = self.remote_choose(which, k).or(action);
                }
                if !menu.done() && (picked.is_none() || matches!(which, remote_rows::Row::Scope | remote_rows::Row::Reach)) {
                    p.menu = Some((c, anchor, menu));
                }
            }
        } else if let Some(which) = p.menu.as_ref().and_then(|m| m.0.checked_sub(voice_row)).filter(|&w| w < voice_rows::ROWS.len()) {
            self.voice_menu(ui, p, which, focused && anchored, view);
        } else if let Some((c, anchor, mut menu)) = p.menu.take() {
            let list: &Choices = if c == step_row { STEP_TEXTS } else if c == shell_row { crate::term::shells() } else if c == editor_row { editor::editors() } else if c == rate_row { &crate::config::FRAME_RATES } else if c == density_row { &crate::config::STAR_DENSITIES } else if c == privacy_row { privacy::MODES } else if c == theme_row { &crate::config::THEMES } else if c == layout_row { &crate::config::LAYOUTS } else if c == rings_row { RINGS } else { &crate::pr::METHODS };
            let items: Vec<String> = list.iter().map(|c| c.0.to_string()).collect();
            let widest = items.iter().map(|i| ui.measure(i, ui.px(13.0), Font::Text)).fold(0.0, f32::max);
            match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
                Some(k) => {
                    menu.closing = true;
                    let at = Vec2::new(anchor.x + anchor.w * 0.5, anchor.y + anchor.h * 0.5);
                    self.wipe_from = Some(ui.input.cursor.filter(|_| ui.input.pressed).unwrap_or(at));
                    *if c == step_row { &mut self.config.step_text } else if c == shell_row { &mut self.config.terminal_shell } else if c == editor_row { &mut self.config.file_editor } else if c == rate_row { &mut self.config.frame_rate } else if c == density_row { &mut self.config.star_density } else if c == privacy_row { &mut self.config.privacy } else if c == theme_row { &mut self.config.theme } else if c == layout_row { &mut self.config.layout } else if c == rings_row { &mut self.config.usage_rings } else { &mut self.config.merge_method } = list[k].1.into();
                    self.config.save();
                    editor::set_editor(&self.config.file_editor);
                }
                None if !menu.closing && (!focused || !anchored || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        p.finding &= p.typing.is_none() && p.adding.is_none() && self.binding.is_none() && self.picker.as_ref().is_none_or(|k| k.closing);
        search_bar(ui, self.search_input, field, focused && p.finding, "Search settings", "Search every section (Ctrl+F)", "settings");
        self.color_picker(ui, view, focused);
        action
    }

    pub(super) fn color_rows(&self) -> Vec<(String, String)> {
        let models = self.config.model_choices().into_iter().map(|(name, id)| (id.to_lowercase(), format!("{name} strands")));
        models.chain([("other".to_string(), "Other model strands".to_string())]).collect()
    }

    pub(super) fn paint(&mut self, k: &Picker, rgb: Option<u32>) {
        match design_rows::slot_of(&k.key) {
            Some((who, field)) => {
                if let Some(slot) = self.design_slot(who, field) {
                    *slot = rgb.map_or(k.was.clone(), |c| format!("#{c:06X}"));
                }
            }
            None => self.set_strand_color(&k.key, rgb.unwrap_or(k.start)),
        }
    }

    pub(super) fn set_strand_color(&mut self, key: &str, rgb: u32) {
        self.config.strand_colors.remove(key);
        crate::scene::live::set_model_colors(&self.config.strand_colors);
        if model_rgb(key) != rgb {
            self.config.strand_colors.insert(key.into(), rgb);
            crate::scene::live::set_model_colors(&self.config.strand_colors);
        }
    }

    /// The picker under a colour row's last swatch: drag in the field for saturation and brightness, along the bar for hue.
    pub(super) fn color_picker(&mut self, ui: &mut Ui, view: Rect, focused: bool) {
        let Some(mut k) = self.picker.take().filter(|k| k.seen) else { return };
        k.seen = false;
        let (opened, slot) = (k.t <= 0.0, design_rows::slot_of(&k.key));
        let floor = if slot.is_some() { 0.0 } else { 0.05 };
        k.t = (k.t + ui.motion_dt() / if k.closing { -FAST } else { FAST }).clamp(0.0, 1.0);
        if k.closing && k.t <= 0.0 {
            return;
        }
        let (pad, gap, w, field, bar_h, foot) = (ui.px(S12), ui.px(S12), ui.px(204.0), ui.px(120.0), ui.px(12.0), ui.px(18.0));
        let h = pad * 2.0 + field + gap + bar_h + gap + foot;
        let (below, above) = (k.anchor.y + k.anchor.h + ui.px(2.0), k.anchor.y - ui.px(2.0) - h);
        let y = if below + h > view.y + view.h && above >= view.y { above } else { below.min(ui.size.y - h - pad) };
        let x = (k.anchor.x + k.anchor.w - w).min(view.x + view.w - w).max(view.x);
        let (right, left) = (k.anchor.x + k.anchor.w + ui.px(2.0), k.anchor.x - ui.px(2.0) - w);
        let x = if y >= below || y + h <= k.anchor.y { x } else if right + w <= view.x + view.w || left < view.x { right } else { left };
        let rect = Rect::new(x.round(), y.round(), w, h);
        k.rect = rect;
        let sv = Rect::new(rect.x + pad, rect.y + pad, w - pad * 2.0, field);
        let bar = Rect::new(sv.x, sv.y + field + gap, sv.w, bar_h);
        if !k.closing {
            ui.hint = None;
            match (k.drag, ui.input.cursor) {
                (None, Some(c)) if ui.input.pressed && !opened && (sv.contains(c) || bar.contains(c)) => k.drag = Some(bar.contains(c)),
                (Some(_), _) if !ui.input.down => {
                    k.drag = None;
                    self.config.save();
                }
                _ => {}
            }
            if let (Some(on_bar), Some(c)) = (k.drag, ui.input.cursor) {
                let across = ((c.x - sv.x) / sv.w).clamp(0.0, 1.0);
                // a strand is never black: 0 is how the config says "the default colour"
                let hsv = if on_bar { [across.min(0.999), k.hsv[1], k.hsv[2]] } else { [k.hsv[0], across, (1.0 - (c.y - sv.y) / sv.h).clamp(floor, 1.0)] };
                if hsv != k.hsv {
                    k.hsv = hsv;
                    self.paint(&k, Some(from_hsv(hsv)));
                }
            }
            if focused {
                let step = if ui.input.mods.shift_key() { 0.1 } else { 0.02 };
                let (x, y) = ((ui.key(NamedKey::ArrowRight) as i32 - ui.key(NamedKey::ArrowLeft) as i32) as f32 * step, (ui.key(NamedKey::ArrowUp) as i32 - ui.key(NamedKey::ArrowDown) as i32) as f32 * step);
                let hsv = nudge(k.hsv, ui.ring.as_deref() == Some("color-hue"), x, y, floor);
                if hsv != k.hsv {
                    k.hsv = hsv;
                    self.paint(&k, Some(from_hsv(hsv)));
                }
            }
            let (accept, cancel) = (focused && ui.key(NamedKey::Enter), focused && ui.key(NamedKey::Escape));
            if cancel {
                k.hsv = to_hsv(k.start);
                self.paint(&k, None);
            }
            if let (true, Some((who, field))) = (accept, slot) {
                let now = self.design_slot(who, field).and_then(|s| crate::design::colours(field, s).first()?.1);
                if now.map(|c| from_hsv(to_hsv(c))) != Some(from_hsv(k.hsv)) {
                    self.paint(&k, Some(from_hsv(k.hsv)));
                }
            }
            if accept || cancel {
                self.config.save();
            }
            let outside = ui.input.pressed && k.drag.is_none() && !ui.input.cursor.is_some_and(|c| rect.contains(c) || k.anchor.contains(c));
            k.closing = outside || accept || cancel;
        }
        let shown = bezier(EASE, k.t);
        ui.occlude(rect);
        ui.popup(rect, ui.px(ROUND_CARD), shown);
        let alpha = std::mem::replace(&mut ui.alpha, shown);
        ui.spectrum(sv, ui.px(6.0), Some(k.hsv[0]));
        ui.spectrum(bar, bar_h, None);
        ui.knob(Vec2::new(sv.x + k.hsv[1] * sv.w, sv.y + (1.0 - k.hsv[2]) * sv.h));
        ui.knob(Vec2::new(bar.x + k.hsv[0] * bar.w, bar.y + bar_h * 0.5));
        let (rgb, dot) = (from_hsv(k.hsv), ui.px(10.0));
        let row = Rect::new(sv.x, bar.y + bar_h + gap, sv.w, foot);
        ui.swatch(Rect::new(row.x, row.y + ((foot - dot) * 0.5).round(), dot, dot), crate::scene::srgb(rgb).extend(1.0).to_array());
        let hex = format!("#{rgb:06X}");
        ui.text_in(&hex, Rect { x: row.x + dot + ui.px(8.0), ..row }, ui.px(12.0), TEXT, Font::Text, None);
        let name = ui.fit(&k.name, ui.px(12.0), Font::Text, row.w - dot - ui.px(72.0));
        let nw = ui.measure(&name, ui.px(12.0), Font::Text);
        ui.text_in(&name, Rect { x: row.x + row.w - nw, ..row }, ui.px(12.0), DIM, Font::Text, None);
        ui.alpha = alpha;
        let n = ui.access.len();
        ui.describe("color-picker", Role::ColorWell, format!("{}, any colour: drag the field or use the arrows, Shift for bigger steps, Tab for the hue bar, Enter keeps it, Esc cancels", k.name), sv);
        ui.describe("color-hue", Role::Slider, format!("{} hue: drag or use the arrows", k.name), bar);
        ui.access[n].value = Some(hex);
        if focused && !k.closing {
            ui.scope(n, true);
        }
        self.picker = Some(k);
    }

    pub(super) fn setting_words(&self, i: usize, [colors, launch, items]: [usize; 3], color_rows: &[(String, String)], logins: &[login_rows::Row], models: &[(String, String, bool)]) -> String {
        let k = i.saturating_sub(launch);
        let dirs = self.config.add_dirs.len();
        let known = self.accounts.1.iter().filter(|a| a.provider() == crate::accounts::CLAUDE).count();
        let adds = known + ACCOUNT_ADDS.len();
        let voice = colors - voice_rows::ROWS.len();
        match HOTKEYS.get(i) {
            Some(h) => format!("{}\t{}", h.1, self.config.key(h.0)),
            None if i == HOTKEYS.len() => "Restore default hotkeys".into(),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::FrameRate => format!("{} {}", RATE_ROW.join("\t"), crate::config::FRAME_RATES.map(|c| c.0).join(" ")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::QuietHours => NUMBERS[5].join("\t"),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Zoom => format!("{} size scale bigger smaller", NUMBERS[7].join("\t")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Layout => format!("{} notes scene", LAYOUT_ROW.join("\t")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Theme => format!("{} {} mode", THEME_ROW.join("\t"), crate::config::THEMES.map(|c| c.0).join(" ")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Privacy => format!("{} {} screen share stream", privacy_ui::ROW.join("\t"), privacy::MODES.iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::StarDensity => format!("{} {}", DENSITY_ROW.join("\t"), crate::config::STAR_DENSITIES.map(|c| c.0).join(" ")),
            None if i < voice - 5 => match TOGGLES[i - HOTKEYS.len() - 1] {
                (name, e) if alert_kind(e) && e != TrayEvent::UsageAlerts => format!("Notifications: {name}"),
                (name, _) => name.into(),
            },
            None if i < voice - 3 => NUMBERS[i + 5 - voice].join("\t"),
            None if i < voice - 2 => format!("{} {}", STEP_ROW.join("\t"), STEP_TEXTS.iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < voice - 1 => format!("{} {}", SHELL_ROW.join("\t"), crate::term::shells().iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < voice => format!("{} {}", EDITOR_ROW.join("\t"), editor::editors().iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < colors => format!("{} voice dictation", voice_rows::ROWS[i - voice].join("\t")),
            None if i < launch => format!("{} colour", color_rows[i - colors].1),
            None if i < items => match LAUNCH.get(k) {
                Some(l) => format!("{}\t{}", l.0, l.1),
                None if k < LAUNCH.len() + dirs => format!("{}\textra folder", privacy::place(&self.config.add_dirs[k - LAUNCH.len()])),
                None if k == LAUNCH.len() + dirs => "Add a folder\tagents can use --add-dir".into(),
                None if k == LAUNCH.len() + dirs + 1 => "Environment variables\tenv.txt".into(),
                None if k == LAUNCH.len() + dirs + 5 => NUMBERS[10].join("\t"),
                None if k == LAUNCH.len() + dirs + 6 => format!("{} memory RAM", NUMBERS[11].join("\t")),
                None if k == LAUNCH.len() + dirs + 7 => NUMBERS[12].join("\t"),
                None if k == LAUNCH.len() + dirs + 8 => NUMBERS[6].join("\t"),
                None if k == LAUNCH.len() + dirs + 9 => AUTO_ULTRA_ROW.join("\t"),
                None if k == LAUNCH.len() + dirs + 10 => "Remotes\tSSH WSL machines distros".into(),
                None if k > LAUNCH.len() + dirs + 10 => {
                    let (j, away) = (k - LAUNCH.len() - dirs - 11, self.remote_rows());
                    match away.get(j) {
                        Some(&r) => self.remote_words(r),
                        None => match self.standard_rows() {
                            rules if j - away.len() < rules.len() => self.standard_words(rules[j - away.len()]),
                            rules => {
                                let (designs, j) = (self.design_rows(), j - away.len() - rules.len());
                                designs.get(j).map(|&r| self.design_words(r)).or_else(|| {
                                    let (vaults, j) = (self.vault_rows(), j - designs.len());
                                    vaults.get(j).map(vault_rows::words).or_else(|| extra_rows::ROWS.get(j - vaults.len()).map(|&r| extra_rows::words(r)))
                                }).unwrap_or_default()
                            }
                        },
                    }
                }
                None => NUMBERS[k - LAUNCH.len() - dirs].join("\t"),
            },
            None => match i - items {
                a if a < known => format!("{}\t{}", self.accounts.1[a].name, self.accounts.1[a].kind),
                a if a < adds => format!("{}\t{}", ACCOUNT_ADDS[a - known].0, ACCOUNT_ADDS[a - known].1),
                a if a < adds + logins.len() => self.login_row_words(logins[a - adds]),
                a => {
                    let (j, ranks) = (a - adds - logins.len(), self.ranking());
                    match (PROVIDERS.get(j), j.checked_sub(PROVIDERS.len() + 3)) {
                        (Some(p), _) => format!("{}\tprovider models", p.name),
                        _ if j == PROVIDERS.len() => format!("{}\t{} usage {}", RINGS_ROW[0], RINGS_ROW[1], RINGS.iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
                        _ if j == PROVIDERS.len() + 1 => self.login_words(),
                        (None, None) => self.limit_words(),
                        (None, Some(k)) => match ranks.get(k) {
                            Some(key) => format!("Continue on {}\tprovider order when one runs out", crate::agents::handoff::label(key)),
                            None => models.get(k - ranks.len()).map_or_else(|| local_rows::words(&crate::local::all(&self.config.servers), k - ranks.len() - models.len()), |m| format!("{}\tmodel", m.0)),
                        },
                    }
                }
            },
        }
    }
}
