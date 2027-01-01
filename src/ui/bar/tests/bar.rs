use super::*;

#[test]
fn reset_times_read_like_the_design() {
    assert_eq!(remaining(2 * 3600 + 15 * 60), "2h15m");
    assert_eq!(remaining(3 * 86400 + 9 * 3600 + 59), "3d9h");
    assert_eq!(remaining(5 * 60 + 30), "5m");
    assert_eq!(remaining(3600 + 5 * 60), "1h05m");
}

#[test]
fn the_longer_bar_label_shrinks_first() {
    assert_eq!(shrink(300.0, 100.0, 50.0), 250.0);
    assert_eq!(shrink(100.0, 300.0, 250.0), 75.0);
    assert_eq!(shrink(200.0, 200.0, 100.0), 150.0);
}

#[test]
fn the_bar_eases_to_its_new_width_when_a_label_changes() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut width = |shell: &mut Shell| {
        frame(&mut ui, shell, Vec::new());
        ui.access.iter().find(|n| n.key == "bar:0").unwrap().rect.w
    };
    let short = width(&mut shell);
    assert_eq!(width(&mut shell), short, "the bar opens at its width");
    shell.config.folder = Some("C:\\work\\a-much-longer-folder-name".into());
    let first = width(&mut shell);
    let settled = (0..30).map(|_| width(&mut shell)).last().unwrap();
    assert!(short < first && first < settled, "{short} {first} {settled}");
}

#[test]
fn usage_shows_percent_and_reset() {
    let w = Window { used: 0.349, resets_at: 1000 + 8100 };
    assert_eq!(usage_text("5h", Some(w), 1000), "5h\t35%\t\u{E72C}2h15m");
    assert_eq!(usage_text("7d", None, 0), "7d\t–");
    assert_eq!([0.6, 0.61, 0.76, 0.91].map(usage_color), [DIM, super::super::super::CAUTION, super::super::super::AMBER, RED]);
    let credits = crate::agents::Credits { used: 12.4, limit: Some(50.0), usd: true };
    let u = Usage { five_hour: w, seven_day: Window { used: 0.62, resets_at: 0 }, fable: None, credits: Some(credits) };
    let lines = usage_lines(Some(u), 1000);
    assert_eq!(lines, "5h\t35%\t\u{E72C}2h15m\n7d\t62%\nCredits\t$12.40 / $50");
    assert_eq!(spoken(&lines), "5h 35% resets in 2h15m, 7d 62%, Credits $12.40 / $50");
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut height = |shell: &mut Shell, at: Option<Vec2>| {
        (ui.input.cursor, ui.input.pressed) = (at, at.is_some());
        frame(&mut ui, shell, Vec::new());
        let rect = |key: &str| ui.access.iter().find(|n| n.key == key).map(|n| n.rect);
        (rect("usage-details").map(|r| r.h), rect("usage:rings").unwrap())
    };
    let (closed, rings) = height(&mut shell, None);
    assert_eq!(closed, None);
    let first = height(&mut shell, Some(Vec2::new(rings.x + 4.0, rings.y + 4.0))).0.unwrap();
    let settled = (0..30).map(|_| height(&mut shell, None)).last().unwrap().0.unwrap();
    assert!(first < settled, "clicking the rings grows the details open: {first} {settled}");
    shell.usage_open = false;
    (0..30).for_each(|_| _ = height(&mut shell, None));
    ui.input.cursor = Some(Vec2::new(rings.x + 4.0, rings.y + 4.0));
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let rested = ui.access.iter().find(|n| n.key == "usage-details").map(|n| n.rect.h);
    assert_eq!((rested, shell.usage_open), (Some(settled), false), "resting on the rings shows the same details a click pins");
}

#[test]
fn rings_show_for_every_enabled_provider_in_settings_order_after_claude_empty_until_it_reports() {
    let w = |used| Window { used, resets_at: 0 };
    let limits = BTreeMap::from([("kiro".to_string(), vec![("Credits".to_string(), w(0.25))]), ("codex".to_string(), vec![("7d".to_string(), w(0.1)), ("5h".to_string(), w(0.5))]), ("gemini".to_string(), Vec::new())]);
    let on = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let ids = |sets: &[RingSet]| sets.iter().map(|s| s.0).collect::<Vec<_>>();
    assert_eq!(ids(&ring_sets(&on(&[]), None, &limits, 0)), ["claude"]);
    assert_eq!(ring_sets(&on(&[]), None, &limits, 0)[0].3, "Usage: not known yet", "only Claude: the tooltip is as before");
    let sets = ring_sets(&on(&["kiro", "copilot", "codex", "gemini", "qwen"]), None, &limits, 0);
    assert_eq!(ids(&sets), ["claude", "codex", "kiro", "copilot", "gemini", "qwen"], "Settings order, numbers or not");
    assert_eq!((sets[1].2.len(), sets[2].3.as_str()), (2, "Kiro\nCredits\t25%"));
    assert_eq!((sets[3].2.as_slice(), sets[4].3.as_str()), ([w(0.0)].as_slice(), "Gemini"), "an empty ring and only the name until it reports");
    assert_eq!(ids(&ring_sets(&on(&["kiro"]), None, &limits, 0)), ["claude", "kiro"], "Codex is off");
    assert_eq!([0, 1, 5].map(|k| next_ring(&sets, k)), ["codex", "kiro", "claude"], "the cycle wraps back to Claude");
}

#[test]
fn the_cycle_layout_shows_one_set_and_a_click_moves_on_while_shift_click_opens_details() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "kiro".into()], ..Config::default() });
    let mut store = Store::default();
    store.limits.insert("kiro".into(), vec![("Credits".into(), Window { used: 0.3, resets_at: 0 })]);
    let keys = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("usage:rings")).map(|a| a.key.clone()).collect::<Vec<_>>();
    let shown = |ui: &Ui| ui.access.iter().find(|a| a.key == "usage:rings").map(|a| a.label.split(' ').next().unwrap_or_default().to_string()).unwrap_or_default();
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(keys(&ui), ["usage:rings", "usage:rings:codex", "usage:rings:kiro"], "side by side by default, Codex too before it has numbers");
    assert!(ui.access.iter().any(|a| a.key == "usage:rings:codex" && a.label == "Codex"), "no placeholder for Codex");
    shell.config.usage_rings = "cycle".into();
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str, shift: bool| {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap();
        ui.input.mods = if shift { winit::keyboard::ModifiersState::SHIFT } else { Default::default() };
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 4.0, r.y + 4.0)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        (ui.input.pressed, ui.input.mods) = (false, Default::default());
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    };
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert_eq!(keys(&ui), ["usage:rings"]);
    assert!(ui.access.iter().any(|a| a.key == "usage:rings" && a.label.contains("Click for the next provider")));
    assert_eq!(shown(&ui), "Claude,");
    press(&mut ui, &mut shell, "usage:rings", false);
    assert_eq!((keys(&ui).len(), shown(&ui).as_str(), shell.config.rings_shown.as_str(), shell.usage_open), (1, "Codex,", "codex", false));
    assert!(ui.access.iter().any(|a| a.key == "usage-details" && a.label.starts_with("Codex")), "the hover card stays up and moves to the next provider");
    press(&mut ui, &mut shell, "usage:rings", false);
    assert_eq!((keys(&ui).len(), shown(&ui).as_str(), shell.config.rings_shown.as_str(), shell.usage_open), (1, "Kiro,", "kiro", false));
    press(&mut ui, &mut shell, "usage:rings", true);
    assert!(shell.usage_open, "Shift+click still opens the details");
    assert!(ui.access.iter().any(|a| a.key == "usage-details" && !a.label.contains("Claude") && a.label.contains("Kiro, Credits 30%")), "the details are the shown provider's");
    shell.usage_open = false;
    press(&mut ui, &mut shell, "usage:rings", false);
    assert_eq!((shown(&ui).as_str(), shell.config.rings_shown.as_str()), ("Claude,", ""), "wraps back to Claude");
}

#[test]
fn each_providers_rings_open_its_own_details_over_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "kiro".into()], ..Config::default() });
    let mut store = Store::default();
    store.limits.insert("kiro".into(), vec![("Credits".into(), Window { used: 0.3, resets_at: 0 })]);
    let mut go = |shell: &mut Shell, key: Option<&str>, pressed: bool, keys: Vec<Key>| {
        let at = key.and_then(|k| ui.access.iter().find(|a| a.key == k)).map(|a| a.rect);
        (ui.input.cursor, ui.input.pressed) = (at.map(|r| Vec2::new(r.x + 4.0, r.y + 4.0)), pressed);
        frame_with(&mut ui, shell, keys, &store, true);
        ui.input.pressed = false;
        (0..60).for_each(|_| drop(frame_with(&mut ui, shell, Vec::new(), &store, true)));
        let card = ui.access.iter().find(|a| a.key == "usage-details").map(|a| (a.label.clone(), a.rect.x));
        (card, at.map(|r| r.x))
    };
    go(&mut shell, None, false, Vec::new());
    let (card, x) = go(&mut shell, Some("usage:rings:kiro"), false, Vec::new());
    assert_eq!(card, x.map(|x| ("Kiro, Credits 30%".to_string(), x)), "resting on Kiro's rings");
    let (card, _) = go(&mut shell, Some("usage:rings"), false, Vec::new());
    assert!(card.is_some_and(|c| c.0.starts_with("Claude,") && !c.0.contains("Kiro")), "moving to Claude's shows Claude's");
    assert!(go(&mut shell, None, false, Vec::new()).0.is_none());
    let mut click = |shell: &mut Shell, key: &str| {
        go(shell, Some(key), true, Vec::new());
        go(shell, None, false, Vec::new()).0.map(|c| c.0.split(',').next().unwrap_or_default().to_string())
    };
    assert_eq!(click(&mut shell, "usage:rings:kiro").as_deref(), Some("Kiro"), "a click keeps it open");
    assert_eq!(click(&mut shell, "usage:rings").as_deref(), Some("Claude"), "another provider's rings take it over");
    assert_eq!(click(&mut shell, "usage:rings"), None, "and the same ones close it");
    shell.focus = Some(1);
    let mut seen = Vec::new();
    for _ in 0..4 {
        let card = go(&mut shell, None, false, vec![Key::Named(NamedKey::Enter)]).0;
        seen.push(card.map(|c| c.0.split(',').next().unwrap_or_default().to_string()).unwrap_or_default());
    }
    assert_eq!(seen, ["Claude", "Codex", "Kiro", ""], "Enter on the rings walks through the providers");
}

#[test]
fn a_codex_plan_locks_only_the_codex_models_it_lacks() {
    set_plan(None, Some("free".into()));
    let found = ["codex:gpt-6.3-astra", "codex:gpt-6-luna", "claude-fable-5-2", "kiro:auto"].map(locked);
    set_plan(None, None);
    assert_eq!(found, [Some("Not on your ChatGPT Free plan".to_string()), None, None, None]);
}

#[test]
fn alt_keys_cycle_defaults_or_change_the_focused_agent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    for key in ["Alt+M", "Alt+E", "Alt+P"] {
        assert!(frame(&mut ui, &mut shell, vec![Key::Shortcut(key.into())]).is_none());
    }
    let c = &shell.config;
    assert_eq!((c.model.as_str(), c.effort.as_str(), c.mode.as_str()), ("claude-opus-5-5", "xhigh", "manual"));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+F".into())]);
    assert_eq!(shell.config.folder, None, "no recent folders, nothing to cycle");
    shell.config.recent = vec![PathBuf::from("C:\\one"), PathBuf::from("C:\\two")];
    let folders: Vec<_> = (0..3).map(|_| {
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+F".into())]);
        shell.config.folder.clone().unwrap_or_default()
    }).collect();
    assert_eq!(folders, ["C:\\one", "C:\\two", "C:\\one"].map(PathBuf::from), "Alt+F cycles the recent folders without reordering them");

    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
    shell.open_aimed(&mut ui, "a".into());
    let mode = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+P".into())], &store, true);
    assert!(matches!(mode, Some(Action::Change(id, Pick::Mode, v)) if id == "a" && v == "acceptEdits"), "the CLI reports Manual as default");
    let model = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+M".into())], &store, true);
    assert!(matches!(model, Some(Action::Change(_, Pick::Model, v)) if v == "claude-fable-5-2"), "an unknown model starts the list over");
    assert_eq!(shell.config.mode, "manual", "changing an agent leaves the defaults alone");
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+P".into())], &store, false).is_none());
    assert_eq!(shell.config.mode, "acceptEdits", "a session Nova does not drive is read-only, so the key sets the default");
}

#[test]
fn a_remote_in_the_folder_menu_asks_for_its_path_and_new_agents_launch_there() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { remotes: crate::agents::demo::remotes(), ..Config::default() });
    shell.repos.demo = Some(crate::agents::demo::repo());
    let _one = crate::remote::ASKING.lock().unwrap_or_else(|e| e.into_inner());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "bar:0");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:2:On devbox…");
    settle(&mut ui, &mut shell);
    assert!(shell.top().remotes && shell.top().adding == Some(FOLDER), "picking a remote asks for the folder there");
    assert_eq!(ui.inputs[shell.top().input].text(), "/home/dev", "its default folder is filled in");
    ui.set_input(shell.top().input, "/home/dev/tide-cli");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    let there = shell.config.remotes[0].remote.path("/home/dev/tide-cli");
    assert_eq!(shell.config.folder.as_ref(), Some(&there));
    assert_eq!(shell.notice.as_deref(), Some("New agents start in /home/dev/tide-cli on devbox"));
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "bar:0" && a.label.contains("tide-cli (")), "the bar names the machine");
    shell.open_prompt(&mut ui, "hello");
    assert!(matches!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]), Some(Action::Launch(p)) if p == "hello"));
}

#[test]
fn the_bars_menus_draw_above_a_card_and_take_its_clicks_and_keys() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    shell.open_prompt(&mut ui, "hello");
    settle(&mut ui, &mut shell);
    for (button, row) in [("more", "Library"), ("bar:1", "Opus 5.5"), ("speed", "Eco mode")] {
        shell.open_prompt(&mut ui, "hello");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, button);
        settle(&mut ui, &mut shell);
        let menu = shell.pick.as_ref().map(|p| p.2.rect).or(shell.speed.as_ref().or(shell.more.as_ref()).map(|m| m.rect)).unwrap();
        let last = |r: Rect| ui.quads.iter().rposition(|q| q.rect == [r.x, r.y, r.w, r.h]).unwrap();
        assert!(last(menu) > last(shell.top().rect), "{button} opens above the card");
        let (key, at) = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.key.ends_with(row)).map(|a| (a.key.clone(), a.rect)).unwrap();
        shell.panels.last_mut().unwrap().rect = Rect::new(at.x - 50.0, at.y - 50.0, at.w + 100.0, at.h + 100.0);
        assert!(click(&mut ui, &mut shell, &key).is_none(), "the card under the menu gets no click");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.top().artifacts, button == "more");
    }
    assert!(shell.config.eco && shell.config.model == "claude-opus-5-5");
    shell.open_prompt(&mut ui, "hello");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "bar:1");
    settle(&mut ui, &mut shell);
    let keys = vec![Key::Named(NamedKey::ArrowDown), Key::Named(NamedKey::Enter)];
    assert!(frame(&mut ui, &mut shell, keys).is_none(), "Enter picks from the menu and does not send the prompt");
    assert_eq!(shell.config.model, "claude-sonnet-5-5");
}

#[test]
fn a_more_row_pins_to_the_bar_and_runs_from_there() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "settings") && !on(&ui, "sessions") && !ui.access.iter().any(|a| a.key.starts_with("pinned:")));
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    let r = ui.access.iter().find(|a| a.key == "menu:0:Session list").unwrap().rect;
    (ui.input.cursor, ui.input.moved) = (Some(Vec2::new(r.x + 20.0, r.y + 5.0)), true);
    frame(&mut ui, &mut shell, Vec::new());
    let spot = |ui: &Ui| ui.access.iter().find(|a| a.key == "more").unwrap().rect.x;
    let before = spot(&ui);
    click(&mut ui, &mut shell, "pin:0:Session list");
    assert_eq!(shell.config.bar_pins, ["sessions"]);
    let path: Vec<f32> = (0..30).map(|_| { frame(&mut ui, &mut shell, Vec::new()); spot(&ui) }).collect();
    let end = path[29];
    assert!(path.iter().any(|x| *x > before + 1.0 && *x < end - 1.0) && path.windows(2).all(|w| w[1] >= w[0] - 1.0), "the bar eases open around a new pin: {before} {path:?}");
    assert!(!shell.sessions.open && shell.more.is_some(), "the pin keeps the menu open and runs nothing");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown), Key::Text("p".into())]);
    assert_eq!(shell.config.bar_pins, ["sessions", "manage"], "P pins the row the keys are on");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    let x = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.x).unwrap();
    assert!(x(&ui, "speed") < x(&ui, "role") && x(&ui, "role") < x(&ui, "pinned:sessions") && x(&ui, "pinned:sessions") < x(&ui, "pinned:manage") && x(&ui, "pinned:manage") < x(&ui, "more"));
    click(&mut ui, &mut shell, "pinned:sessions");
    assert!(shell.sessions.open);
    click(&mut ui, &mut shell, "pinned:sessions");
    assert!(!shell.sessions.open);
    settle(&mut ui, &mut shell);
    shell.focus_bar();
    (0..7).for_each(|_| drop(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight)])));
    assert_eq!(shell.focus_key().as_deref(), Some("pinned:manage"));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    settle(&mut ui, &mut shell);
    assert!(shell.top().tasks, "a group opens on its first tab, or the one it showed last");
    shell.config.bar_pins = shell.more_items(0).iter().map(|m| m.1.to_string()).filter(|id| !id.is_empty()).collect();
    settle(&mut ui, &mut shell);
    let shown = ui.access.iter().filter(|a| a.key.starts_with("pinned:")).count();
    let more = ui.access.iter().find(|a| a.key == "more").unwrap().rect;
    assert!(shown > 5 && more.x + more.w < ui.size.x, "pins show while they fit: {shown}");
}

#[test]
fn the_mode_button_shows_the_focused_chats_mode() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { eco: true, last_mode: "eco".into(), ..Config::default() });
    let mut store = Store::default();
    for (id, model) in [("a", "claude-sonnet-5-6"), ("b", ""), ("c", ""), ("d", "claude-opus-5-6")] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: model.into(), mode: String::new() });
    }
    shell.moded = [("a", "feather"), ("b", crate::config::NO_MODE), ("d", "eco")].map(|(id, m)| (id.to_string(), m.to_string())).into();
    let said = |ui: &mut Ui, shell: &mut Shell| {
        frame_with(ui, shell, Vec::new(), &store, false);
        ui.access.iter().find(|a| a.key == "speed").unwrap().label.clone()
    };
    assert_eq!(said(&mut ui, &mut shell), "New agents start in eco mode");
    for (id, want) in [("a", "This chat is in feather mode"), ("b", "This chat is in no mode"), ("a", "This chat is in feather mode"), ("c", "New agents start in eco mode")] {
        shell.open_aimed(&mut ui, id.into());
        let got = said(&mut ui, &mut shell);
        assert!(got.starts_with(want), "{id}: {got}");
    }
    shell.config.eco = false;
    let icon = |ui: &Ui| {
        let r = ui.access.iter().find(|a| a.key == "speed").unwrap().rect;
        ui.texts.iter().filter(|t| r.contains(t.pos)).filter_map(|t| if let crate::ui::Src::Label(k) = t.src { Some(k) } else { None }).collect::<Vec<_>>()
    };
    shell.open_aimed(&mut ui, "b".into());
    (0..40).for_each(|_| _ = said(&mut ui, &mut shell));
    let chat = icon(&ui);
    shell.more_run(&mut ui, "manage", None);
    (0..40).for_each(|_| _ = said(&mut ui, &mut shell));
    assert_eq!(icon(&ui), chat, "a card over a chat in no mode keeps the icon");
    for id in ["a", "d", "a"] {
        shell.open_aimed(&mut ui, id.into());
        said(&mut ui, &mut shell);
        let r = ui.access.iter().find(|a| a.key == "speed").unwrap().rect;
        assert!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == crate::ui::LIT), "{id} is not running, and its icon is still lit");
    }
}

#[test]
fn the_bolt_menu_picks_one_mode_for_new_agents() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "speed");
    settle(&mut ui, &mut shell);
    for (i, name) in ["Fast mode", "Persistent mode", "Eco mode", "Feather mode", "Ultracode"].into_iter().enumerate() {
        click(&mut ui, &mut shell, &format!("menu:{i}:{name}"));
        settle(&mut ui, &mut shell);
        let c = &shell.config;
        assert_eq!([c.fast_mode, c.persistent, c.eco, c.feather, c.ultracode].map(usize::from), std::array::from_fn(|k| (k == i) as usize), "one mode at a time");
    }
    assert!(shell.speed.as_ref().is_none_or(|m| m.closing), "picking ultracode closes the menu so its warning shows");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "speed");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:4:Ultracode");
    assert!(!shell.config.ultracode, "a second click turns it off");
    assert_eq!(shell.config.last_mode, "ultracode", "the bar keeps showing the last mode used");
    assert!(shell.wants_keys(), "an open menu gets Escape");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    assert!(shell.speed.is_none(), "Escape closes it");
}

#[test]
fn the_specialization_button_sets_the_next_new_chat_and_starts_a_coordinator() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    let x = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect.x;
    assert!(x(&ui, "speed") < x(&ui, "role") && x(&ui, "role") < x(&ui, "more"));
    let said = |ui: &Ui| ui.access.iter().find(|a| a.key == "role").unwrap().label.clone();
    assert!(said(&ui).ends_with(": none"), "{}", said(&ui));
    click(&mut ui, &mut shell, "role");
    settle(&mut ui, &mut shell);
    for (i, r) in crate::roles::ROLES.iter().enumerate() {
        click(&mut ui, &mut shell, &format!("menu:{i}:{}", r.name));
        settle(&mut ui, &mut shell);
        assert_eq!(shell.next_role, r.id, "one at a time, beside any mode");
    }
    assert_eq!(said(&ui), "The next new chat starts with the specialization Ship");
    click(&mut ui, &mut shell, "menu:6:Ship");
    assert!(shell.next_role.is_empty() && shell.config.mode_on().is_none(), "a second click turns it off");
    assert!(click(&mut ui, &mut shell, "menu:7:New coordinator").is_none(), "no project, no coordinator");
    assert!(ui.access.iter().any(|a| a.key == "menu:7:New coordinator" && a.label.contains("works in a project")), "the row says why");
    shell.config.folder = Some("/api".into());
    shell.config.projects = vec![crate::config::Project { folder: "/api".into(), ..Default::default() }];
    settle(&mut ui, &mut shell);
    assert!(matches!(click(&mut ui, &mut shell, "menu:7:New coordinator"), Some(Action::Coordinate(f)) if f == Path::new("/api")));
    settle(&mut ui, &mut shell);
    assert!(shell.roles_menu.is_none(), "starting one closes the menu");
}

#[test]
fn an_open_chat_wears_its_own_specialization_and_is_told_with_the_next_message() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { projects: vec![crate::config::Project { name: "api".into(), folder: "/w".into(), coordinator: "lead".into(), ..Default::default() }], ..Config::default() });
    let mut store = Store::default();
    for (id, model) in [("a", "claude-opus-5-6"), ("lead", "claude-opus-5-6"), ("codex", "codex:gpt-6.3")] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: model.into(), mode: String::new() });
    }
    store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "Helper".into(), model: None });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, false)));
    let at = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, false);
        ui.input.pressed = false;
        settle(ui, shell);
        action
    };
    let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).unwrap().label.clone();
    shell.open_aimed(&mut ui, "a".into());
    settle(&mut ui, &mut shell);
    assert!(said(&ui, "role").starts_with("This chat has no specialization"));
    at(&mut ui, &mut shell, "role");
    at(&mut ui, &mut shell, "menu:1:Bug hunt");
    assert!(shell.role_of("a") == "bugs" && shell.next_role.is_empty(), "it is the open chat's, though the chat is not running");
    assert!(shell.role_due("a", "/compact").is_none(), "a command goes out unchanged");
    assert!(shell.role_due("a", "try it").is_some_and(|n| n.contains("Bug hunt") && n.contains("impatient user")));
    shell.role_told("a");
    assert!(shell.role_due("a", "more").is_none(), "told once");
    shell.role_lost("a");
    assert!(shell.role_due("a", "more").is_some(), "and again after a compaction");
    shell.role_told("a");
    shell.carry_role("a", "fork", true);
    shell.carry_role("a", "cut", false);
    assert!(shell.role_due("fork", "x").is_none() && shell.role_due("cut", "x").is_some());
    at(&mut ui, &mut shell, "menu:1:Bug hunt");
    assert!(shell.role_due("a", "x").is_some_and(|n| n.contains("ended the Bug hunt")));
    shell.open_aimed(&mut ui, "sub".into());
    settle(&mut ui, &mut shell);
    at(&mut ui, &mut shell, "menu:0:UI review");
    assert_eq!(shell.role_of("a"), "ui", "a subagent's pane sets its chat");
    let r = ui.access.iter().find(|a| a.key == "role").unwrap().rect;
    assert!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == crate::ui::LIT), "lit, as the mode button is");
    shell.open_aimed(&mut ui, "a".into());
    settle(&mut ui, &mut shell);
    assert!(matches!(at(&mut ui, &mut shell, "menu:7:Make coordinator"), Some(Action::Promote(id)) if id == "a"));
    for (id, why) in [("lead", "already coordinates api"), ("codex", "runs on Claude")] {
        shell.open_aimed(&mut ui, id.into());
        settle(&mut ui, &mut shell);
        if shell.roles_menu.is_none() {
            at(&mut ui, &mut shell, "role");
        }
        assert!(at(&mut ui, &mut shell, "menu:7:Make coordinator").is_none() && said(&ui, "menu:7:Make coordinator").contains(why), "{id}");
        let r = ui.access.iter().find(|a| a.key == "menu:7:Make coordinator").unwrap().rect;
        assert_eq!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == crate::ui::LIT), id == "lead", "only a coordinator's icon is lit");
        assert!(!ui.quads.iter().any(|q| q.color == crate::ui::SELECTED && q.rect == [r.x, r.y, r.w, r.h]), "no fill behind it");
    }
}

#[test]
fn ultracode_warns_when_picked_and_an_open_chat_can_turn_it_off() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
    let at = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        action
    };
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    settle(&mut ui, &mut shell);
    at(&mut ui, &mut shell, "speed");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "menu:4:Ultracode" && a.label.ends_with(ULTRA_TIP)), "its tooltip");
    at(&mut ui, &mut shell, "menu:4:Ultracode");
    assert!(shell.config.ultracode && shell.notice.as_deref() == Some(ULTRA_WARN), "one mode, with its warning");
    shell.moded.insert("a".into(), crate::modes::ULTRACODE.into());
    shell.open_aimed(&mut ui, "a".into());
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().find(|a| a.key == "speed").is_some_and(|a| a.label.starts_with("This chat is in ultracode")));
    at(&mut ui, &mut shell, "speed");
    settle(&mut ui, &mut shell);
    let action = at(&mut ui, &mut shell, "menu:4:Ultracode");
    assert!(matches!(action, Some(Action::Unmode(id)) if id == "a") && !shell.config.ultracode, "off for the chat and for new agents");
    shell.moded.insert("a".into(), "eco".into());
    shell.config.set_mode("eco");
    settle(&mut ui, &mut shell);
    let r = ui.access.iter().find(|a| a.key == "menu:2:Eco mode").unwrap().rect;
    assert!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == crate::ui::LIT), "the mode that is on is lit in the row too");
    let action = at(&mut ui, &mut shell, "menu:2:Eco mode");
    assert!(matches!(action, Some(Action::Unmode(id)) if id == "a") && !shell.config.eco, "every mode turns off for the open chat, not only ultracode");
}

#[test]
fn the_needs_you_pill_counts_agents_and_its_hotkey_opens_each_in_turn() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    for id in ["idle", "a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    }
    for (id, tool) in [("a", "Write"), ("b", "AskUserQuestion")] {
        let p = crate::agents::Permission { request_id: "r".into(), tool: tool.into(), description: "x".into(), input: serde_json::json!({}), tool_use: String::new(), suggestions: Default::default() };
        store.apply(id, AgentEvent::Permission(Some(p)));
    }
    for _ in 0..30 {
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    }
    let label = ui.access.iter().find(|a| a.key == "needs").map(|a| a.label.clone()).unwrap_or_default();
    assert!(label.starts_with("Needs you:") && label.contains("permission for Write") && label.contains("a question"), "{label}");
    assert_eq!(needing(&store).len(), 2, "a chat that only finished its turn asks for nothing");
    let open = |ui: &mut Ui, shell: &mut Shell| {
        frame_with(ui, shell, vec![Key::Shortcut("Alt+U".into())], &store, true);
        shell.panels.last().and_then(|p| p.aim.clone())
    };
    assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("a"));
    assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("b"));
    assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("a"));
}

#[test]
fn a_picker_marks_the_current_choice() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "bar:2");
    settle(&mut ui, &mut shell);
    let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
    assert_eq!(label(&ui, "menu:2:High").as_deref(), Some("High, current"));
    assert_eq!(label(&ui, "menu:0:Low").as_deref(), Some("Low"));
}

#[test]
fn the_arrow_keys_step_over_the_more_menus_separators() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    for _ in 0..5 {
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    }
    assert_eq!(shell.more.as_ref().map(|m| m.sel), Some(6));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    assert_eq!(shell.more.as_ref().map(|m| m.sel), Some(4));
}

#[test]
fn the_coordinator_hotkey_starts_one_in_the_bars_or_the_open_chats_project() {
    let mut ui = Ui::new();
    let project = |name: &str| crate::config::Project { name: name.into(), folder: format!("/work/{name}").into(), folders: vec![format!("/work/{name}-docs").into()], ..Default::default() };
    let mut shell = Shell::new(&mut ui, Config { projects: vec![project("api"), project("web")], ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/web-docs".into(), model: "m".into(), mode: "auto".into() });
    let press = |shell: &mut Shell, ui: &mut Ui| match frame_with(ui, shell, vec![Key::Shortcut("Alt+L".into())], &store, true) {
        Some(Action::Coordinate(f)) => Some(f),
        _ => None,
    };
    assert!(press(&mut shell, &mut ui).is_none() && !shell.notice_ok && shell.notice.as_deref().is_some_and(|n| n.contains("project")), "no project folder is picked");
    shell.config.folder = Some("/work/api".into());
    assert_eq!(press(&mut shell, &mut ui), Some("/work/api".into()));
    shell.open_aimed(&mut ui, "a".into());
    assert_eq!(press(&mut shell, &mut ui), Some("/work/web".into()), "the open chat's project wins over the bar's folder");
}
