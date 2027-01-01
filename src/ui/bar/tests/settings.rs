use super::*;

#[test]
fn a_settings_name_too_long_for_its_row_ends_before_the_control() {
    let mut ui = Ui::new();
    ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
    let label = Rect::new(10.0, 0.0, 300.0, 32.0);
    let mut width = |name: &str, until: f32| row_name(&mut ui, name, label, until, TEXT, label);
    let longest = TOGGLES.iter().map(|t| t.0).max_by_key(|n| n.len()).unwrap();
    assert!(width(longest, 160.0) <= 138.0 && width(longest, 160.0) > 100.0);
    assert!(width(longest, f32::INFINITY) <= label.w);
    assert_eq!(width("Zoom", 160.0), width("Zoom", f32::INFINITY));
}

#[test]
fn a_number_row_takes_typed_digits_and_enter_saves() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    shell.settings_tab = 7;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let quiet = format!("toggle:{}", TOGGLES.iter().position(|t| t.1 == TrayEvent::QuietHours).unwrap());
    shell.panels.last_mut().unwrap().scroll.target = 250.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, &quiet);
    frame(&mut ui, &mut shell, vec![Key::Text("22-7".into()), Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.quiet_hours, "22:00-07:00", "quiet hours are kept as clock times");
    frame(&mut ui, &mut shell, Vec::new());
    click(&mut ui, &mut shell, &quiet);
    frame(&mut ui, &mut shell, vec![Key::Text("x".into()), Key::Named(NamedKey::Enter)]);
    assert!(shell.config.quiet_hours == "22:00-07:00" && shell.notice.as_deref().is_some_and(|n| n.contains("22-7")), "hours that cannot be read are refused");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    frame(&mut ui, &mut shell, Vec::new());
    shell.settings_tab = 1;
    shell.panels.last_mut().unwrap().scroll.target = 200.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "strands");
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.access.iter().any(|a| a.key == "number-field"));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Backspace), Key::Text("1x2".into()), Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.max_strands, 12, "letters are dropped and the last digit typed with Enter counts");
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!ui.access.iter().any(|a| a.key == "number-field"));
    click(&mut ui, &mut shell, "strands");
    frame(&mut ui, &mut shell, vec![Key::Text("3".into()), Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.max_strands, 3, "typing replaces the old value");
    frame(&mut ui, &mut shell, Vec::new());
    click(&mut ui, &mut shell, "strands");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.max_strands, 3, "Enter with nothing typed keeps it");
}

#[test]
fn the_theme_turns_console_light_with_a_reveal_and_leaves_orbit_dark() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let theme = || vec![Key::Shortcut(Config::default().key("theme").into())];
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(shell.flat() && ui.light == 0.0 && !ui.lit());
    frame(&mut ui, &mut shell, theme());
    assert!(shell.config.theme == "light" && ui.snap && ui.light == 0.0, "the old look is drawn once more and kept");
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!ui.snap && ui.light == 1.0 && ui.wipe.is_some_and(|(at, _)| at == ui.size * 0.5), "a key reveals from the middle");
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.wipe.is_none() && ui.light == 1.0);
    shell.config.layout = "orbit".into();
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert_eq!(ui.light, 0.0, "Orbit is always dark");
    frame(&mut ui, &mut shell, theme());
    assert!(shell.config.theme == "dark" && !ui.snap && ui.wipe.is_none(), "nothing to reveal in Orbit");
    shell.config.layout = "console".into();
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    (shell.config.theme, shell.system_light, ui.reduced) = ("system".into(), true, true);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.light == 1.0 && !ui.snap && ui.wipe.is_none(), "reduced motion follows the system at once");
}

#[test]
fn zoom_keys_work_in_console_only_and_a_small_window_caps_them() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| drop(frame(ui, shell, vec![Key::Shortcut(Config::default().key(key).into())]));
    press(&mut ui, &mut shell, "zoom_in");
    assert!(shell.config.zoom == 100 && shell.zoom_for(Vec2::new(1280.0, 800.0)) == 1.0);
    shell.config.zoom = 150;
    assert_eq!(shell.zoom_for(Vec2::new(1280.0, 800.0)), 1.0, "Orbit ignores a saved zoom");
    (shell.config.zoom, shell.config.layout) = (100, "console".into());
    shell.zoom_for(Vec2::new(1280.0, 840.0));
    press(&mut ui, &mut shell, "zoom_in");
    assert!(shell.config.zoom == 110 && shell.notice.as_deref() == Some("Zoom 110%"));
    (0..12).for_each(|_| press(&mut ui, &mut shell, "zoom_in"));
    assert_eq!(shell.config.zoom, 200);
    assert_eq!(shell.zoom_for(Vec2::new(1280.0, 840.0)), 2.0);
    assert_eq!(shell.zoom_for(Vec2::new(960.0, 840.0)), 1.5, "a small window keeps room for the layout");
    assert_eq!(shell.zoom_for(Vec2::new(400.0, 300.0)), 1.0, "a tiny one never goes under 100% by itself");
    press(&mut ui, &mut shell, "zoom_reset");
    press(&mut ui, &mut shell, "zoom_out");
    assert_eq!(shell.config.zoom, 90);
    assert_eq!(shell.zoom_for(Vec2::new(400.0, 300.0)), 0.9);
}

#[test]
fn picker_arrows_move_saturation_and_value_or_the_hue_and_stop_at_the_edges() {
    assert_eq!(nudge([0.5, 0.5, 0.5], false, 0.25, -0.25, 0.05), [0.5, 0.75, 0.25], "right adds saturation, down takes value");
    assert_eq!(nudge([0.5, 0.5, 0.5], true, 0.25, 0.0, 0.05), [0.75, 0.5, 0.5], "on the hue bar the arrows move the hue");
    assert_eq!(nudge([0.9, 1.0, 0.1], false, 0.5, -0.5, 0.05), [0.9, 1.0, 0.05], "never past full or down to black");
    assert_eq!(from_hsv(nudge([0.9, 1.0, 0.1], false, 0.5, -0.5, 0.0)), 0, "a design colour can be black");
    assert_eq!(nudge([0.9, 1.0, 0.1], true, 0.5, 0.0, 0.05)[0], 0.999);
}

#[test]
fn picker_colours_survive_the_trip_through_hue_saturation_and_value() {
    for (_, rgb) in PALETTE.into_iter().chain([("", 0x000001), ("", 0xFFFFFF), ("", 0x12AB34)]) {
        assert_eq!(from_hsv(to_hsv(rgb)), rgb, "{rgb:06X}");
    }
    assert_eq!((from_hsv([0.0, 1.0, 1.0]), from_hsv([1.0 / 3.0, 1.0, 1.0]), from_hsv([2.0 / 3.0, 1.0, 0.5])), (0xFF0000, 0x00FF00, 0x000080));
}

#[test]
fn the_more_menu_opens_settings_where_a_row_rebinds_and_a_taken_chord_swaps() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!ui.access.iter().any(|a| a.key == "gear"), "the gear moved off the bar");
    click(&mut ui, &mut shell, "more");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "settings");
    assert!(shell.top().settings && shell.prompt_open());
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(!ui.access.iter().any(|a| a.key == "hotkey:allow"), "settings open on General");
    click(&mut ui, &mut shell, "settings-tab:Hotkeys");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "hotkey:allow");
    assert_eq!(shell.binding, Some("allow"));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+C".into())]);
    assert_eq!(shell.binding, Some("allow"), "Ctrl+C stays for copying");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+N".into())]);
    assert_eq!((shell.config.key("allow"), shell.config.key("deny"), shell.binding), ("Ctrl+N", "Ctrl+Y", None));
    for key in [NamedKey::ArrowDown, NamedKey::ArrowDown, NamedKey::Enter] {
        frame(&mut ui, &mut shell, vec![Key::Named(key)]);
    }
    assert_eq!(shell.binding, Some("deny"), "arrows and Enter pick a row");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(shell.binding.is_none() && !shell.top().closing, "Escape cancels the capture before it closes the card");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    assert!(shell.top().closing, "Ctrl+, closes it again");
}

#[test]
fn the_settings_search_lists_matching_rows_from_every_tab() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("FOLDER".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let keys: Vec<&str> = ui.access.iter().map(|a| a.key.as_str()).filter(|k| k.starts_with("hotkey:") || k.starts_with("launch:") || k.starts_with("toggle:")).collect();
    let privacy = format!("toggle:{}", TOGGLES.iter().position(|t| t.1 == TrayEvent::Privacy).unwrap());
    assert_eq!(keys[..4], [privacy.as_str(), "launch:1", "launch:23", "launch:11"], "rows from General, New agents, Behaviour, then Hotkeys, by label or tip, any case");
    ui.set_input(shell.search_input, "compact at");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "launch:15");
    assert!(shell.config.compact_early == Some(false) && !shell.config.continue_on_reset, "it shows what Claude Code does, and a click is Nova's own choice");
    assert_eq!(ui.access.iter().find(|a| a.key == "launch:15").and_then(|a| a.value.clone()).as_deref(), Some("on"), "drawn before the click");
    click(&mut ui, &mut shell, "launch:15");
    assert_eq!(shell.config.compact_early, None, "and back to following Claude Code");
    frame(&mut ui, &mut shell, vec![Key::Text("zzz".into())]);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!ui.access.iter().any(|a| a.key.starts_with("launch:") || a.key.starts_with("hotkey:")), "nothing matches");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.inputs[shell.search_input].text().is_empty() && !shell.top().closing, "Escape clears the search first");
    assert!(ui.access.iter().any(|a| a.key == "heading:App"), "and General is back");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(shell.top().closing, "then closes the card");
}

#[test]
fn a_settings_toggle_asks_for_the_tray_change() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let heads = |ui: &Ui| ui.access.iter().filter_map(|a| a.key.strip_prefix("heading:").map(String::from)).collect::<Vec<_>>();
    assert_eq!(heads(&ui)[..2], ["Privacy", "App"], "General is grouped under subheadings");
    let alerts: Vec<String> = TOGGLES.iter().enumerate().filter(|t| alert_row(t.1.1)).map(|(i, _)| format!("toggle:{i}")).collect();
    assert!(!ui.access.iter().any(|a| alerts.contains(&a.key)), "General holds no notification row");
    assert!(shell.setting_rows(&ui).sections[0].iter().all(|i| TOGGLES.get(i - HOTKEYS.len() - 1).is_none_or(|t| !alert_row(t.1))));
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(heads(&ui).iter().any(|h| h == "Terminal and editor"));
    frame(&mut ui, &mut shell, Vec::new());
    click(&mut ui, &mut shell, "settings-tab:Notifications");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert_eq!(heads(&ui)[0], "What to tell you");
    let toggle = ui.access.iter().find(|a| a.key == "toggle:2").expect("Notifications starts with the switch for all of them");
    assert_eq!(toggle.value.as_deref(), Some("on"), "notifications start on");
    assert!(matches!(click(&mut ui, &mut shell, "toggle:2"), Some(Action::Tray(TrayEvent::Notifications))));
    assert!(matches!(click(&mut ui, &mut shell, "toggle:3"), Some(Action::Tray(TrayEvent::AlertPermission))), "each kind has its own switch");
    assert!(TOGGLES.iter().skip(3).take_while(|t| t.1 != TrayEvent::AlertSubagents).all(|t| alert_kind(t.1)));
    shell.config.hotkeys.insert("model".into(), "Alt+J".into());
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+5".into())]);
    (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let card = shell.top().rect;
    ui.input.cursor = Some(Vec2::new(card.x + card.w * 0.5, card.y + card.h * 0.5));
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "restore");
    assert!(shell.config.hotkeys.is_empty(), "Ctrl+5 opens Hotkeys, where restore sits at the end");
    click(&mut ui, &mut shell, "settings-tab:New agents");
    (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert_eq!(heads(&ui)[..2], ["Agents", "Folders and environment"], "New agents is grouped under subheadings");
    assert!(!ui.access.iter().any(|a| a.label == "Fast mode"), "fast mode lives in the bar's bolt menu only");
    assert!(click(&mut ui, &mut shell, "launch:2").is_none() && !shell.config.wide_context, "launch options flip in the config");
    assert!(click(&mut ui, &mut shell, "launch:4").is_none() && shell.config.chrome, "Claude in Chrome for new agents");
    assert!(matches!(click(&mut ui, &mut shell, "launch:23"), Some(Action::AddDir)));
    click(&mut ui, &mut shell, "settings-tab:Behaviour");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert_eq!(heads(&ui)[..2], ["Pull requests", "Chats"]);
    assert!(click(&mut ui, &mut shell, "launch:6").is_none() && shell.config.auto_merge, "Auto-merge when green for new chats");
    click(&mut ui, &mut shell, "launch:8");
    (0..20).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let rebase = ui.access.iter().find(|a| a.label.starts_with("Rebase")).map(|a| a.key.clone()).expect("the merge method dropdown lists Rebase");
    click(&mut ui, &mut shell, &rebase);
    assert_eq!(shell.config.merge_method, "rebase", "the dropdown picks the merge method");
    (0..20).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    shell.panels.last_mut().unwrap().scroll.target = 160.0;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(click(&mut ui, &mut shell, "launch:9").is_none() && shell.config.suggestions, "next prompt suggestions");
    assert!(!shell.config.calls && click(&mut ui, &mut shell, "launch:10").is_none() && shell.config.calls, "chats can call other chats, off until switched on");
    assert!(!shell.config.shared_memory && click(&mut ui, &mut shell, "launch:11").is_none() && shell.config.shared_memory, "shared memory, off until switched on");
    assert!(!shell.config.unified_instructions && click(&mut ui, &mut shell, "launch:12").is_none() && shell.config.unified_instructions, "one instructions file, off until switched on");
    assert!(!shell.config.artifacts && click(&mut ui, &mut shell, "launch:16").is_none() && shell.config.artifacts, "Claude Artifacts, off until switched on");
    assert!(!shell.config.share && click(&mut ui, &mut shell, "launch:13").is_none() && shell.config.share, "sharing with every CLI, off until switched on");
    assert!(!shell.config.continue_on_reset && click(&mut ui, &mut shell, "launch:14").is_none() && shell.config.continue_on_reset, "carrying on after a limit resets, off until switched on");
    shell.panels.last_mut().unwrap().scroll.target = 260.0;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(!shell.config.computer && click(&mut ui, &mut shell, "launch:17").is_none() && shell.config.computer, "computer use, off until switched on");
    assert!(!shell.config.timeline && click(&mut ui, &mut shell, "launch:18").is_none() && shell.config.timeline, "the plan timeline, off until switched on");
    assert!(!shell.config.estimates && click(&mut ui, &mut shell, "launch:19").is_none() && shell.config.estimates, "time estimates, off until switched on");
    shell.panels.last_mut().unwrap().scroll.target = 300.0;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(!shell.config.lessons && click(&mut ui, &mut shell, "launch:20").is_none() && shell.config.lessons, "learning, off until switched on");
    assert!(!shell.config.accept_lessons && click(&mut ui, &mut shell, "launch:21").is_none() && shell.config.accept_lessons, "accepting lessons, off until switched on");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
    (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let default = ui.access.iter().find(|a| a.label == "Claude subscription, Sign in").expect("Ctrl+6 opens Accounts with the default first");
    assert_eq!(default.value.as_deref(), Some("in use"));
    for add in ["Add a Claude login", "Add an API key", "Add a Bedrock profile", "Add a Vertex profile"] {
        assert!(ui.access.iter().any(|a| a.label == add), "{add} is offered");
    }
}

#[test]
fn each_model_has_a_colour_row_a_switch_and_move_buttons_and_a_provider_has_a_sign_in() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.clis = (f32::MAX, std::array::from_fn(|k| k == 0));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let rows = |shell: &Shell| shell.color_rows().into_iter().map(|r| r.1).collect::<Vec<_>>();
    assert_eq!(rows(&shell), ["Fable 5.2 strands", "Opus 5.5 strands", "Sonnet 5.5 strands", "Haiku 5.5 strands", "Other model strands"]);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())]);
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.access.iter().any(|a| a.key == "color:0" && a.label.starts_with("Fable 5.2 strands")), "Visual lists them");
    shell.config.toggle_model("claude-opus-5-5");
    assert_eq!(rows(&shell).len(), 4, "a model that is off has no colour row");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())]);
    shell.panels.last_mut().unwrap().scroll.target = 200.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.access.iter().any(|a| a.key == "heading:Usage on the bar"), "Providers has subheadings");
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone())).unwrap_or_else(|| panic!("{key} is not on screen"));
    assert_eq!(node(&ui, "model:claude-opus-5-5").1.as_deref(), Some("off"), "it keeps its row on Providers");
    assert!(ui.access.iter().any(|a| a.key == "heading:Models"), "and a heading over the models");
    assert!(ui.access.iter().any(|a| a.label.starts_with("Provider letters on the bar")), "the bar's provider switches moved here from General");
    assert_eq!(node(&ui, "model:claude-fable-5-2").1.as_deref(), Some("on"));
    assert!(node(&ui, "model-switch:claude-opus-5-5").0.contains("Opus 5.5"));
    assert!(node(&ui, "model-up:claude-haiku-5-5").0.ends_with("Move up (hold Shift to move it to the top)"));
    ui.input.mods = winit::keyboard::ModifiersState::SHIFT;
    frame(&mut ui, &mut shell, Vec::new());
    assert!(node(&ui, "model-down:claude-fable-5-2").0.ends_with("Move to the bottom"), "Shift turns the move buttons into top and bottom");
    ui.input.mods = winit::keyboard::ModifiersState::empty();
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
    (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(!ui.access.iter().any(|a| a.key == "signin:gemini"), "a CLI that is not installed has no sign-in row");
    assert_eq!(node(&ui, "signin:codex").1, None, "unknown stays unmarked");
    shell.signed.1.lock().unwrap()[0] = true;
    frame(&mut ui, &mut shell, Vec::new());
    assert_eq!(node(&ui, "signin:codex").1.as_deref(), Some("signed in"));
    assert!(matches!(click(&mut ui, &mut shell, "signin:codex"), Some(Action::SignIn("codex", None))));
}

#[test]
fn accounts_settings_groups_each_providers_logins_picks_one_and_asks_before_removing() {
    use crate::accounts::{Account, State};
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], ..Config::default() });
    let long = "A login with a very long name that would never fit beside its plan and its remove button";
    let extra = |n: &str| Account { name: n.into(), kind: "Codex login".into() };
    let settle = |ui: &mut Ui, shell: &mut Shell| {
        for _ in 0..12 {
            shell.accounts = (false, vec![Account { name: crate::accounts::DEFAULT.into(), kind: "Subscription".into() }, extra(long), extra("Work")]);
            shell.clis = (ui.time, PROVIDERS.each_ref().map(|p| p.id == "codex" || p.id == "kiro"));
            frame(ui, shell, Vec::new());
        }
    };
    shell.login_states.lock().unwrap().insert("codex/Work".into(), State { signed: true, pays: Some(false), plan: Some("plus".into()) });
    shell.login_states.lock().unwrap().insert("kiro".into(), State { signed: true, pays: None, plan: Some("student".into()) });
    shell.signed.1.lock().unwrap()[PROVIDERS.iter().position(|p| p.id == "kiro").unwrap()] = true;
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
    settle(&mut ui, &mut shell);
    let value = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("{key} is not on screen")).value.clone();
    assert!(matches!(click(&mut ui, &mut shell, "signin:claude"), Some(Action::Slash(None, name, _)) if name == "login"), "a Claude login that is not signed in offers it like the others");
    for (plan, words) in [(Some("max"), "Claude Max"), (None, "Signed in")] {
        shell.login_states.lock().unwrap().insert("claude".into(), State { signed: true, pays: Some(false), plan: plan.map(String::from) });
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.label == format!("{}, {words}", crate::accounts::DEFAULT)) && !ui.access.iter().any(|a| a.key == "signin:claude"), "{words}");
    }
    let rows = shell.login_rows(1);
    assert_eq!((rows.len(), shell.login_head(&rows, 5)), (6, Some("One login only")), "Kiro has no way to keep a second login");
    for head in ["heading:Claude", "heading:Codex"] {
        assert!(ui.access.iter().any(|a| a.key == head), "{head}");
    }
    assert_eq!((value(&ui, "login:codex").as_deref(), value(&ui, "login:codex/Work").as_deref()), (Some("in use"), Some("not in use")));
    assert_eq!((value(&ui, "signin:codex/Work").as_deref(), value(&ui, &format!("signin:codex/{long}"))), (Some("signed in, codex plus"), None));
    assert!(matches!(click(&mut ui, &mut shell, "signin:codex/Work"), Some(Action::SignIn("codex", Some(n))) if n == "Work"));
    settle(&mut ui, &mut shell);
    let r = ui.access.iter().find(|a| a.key == "login:codex/Work").unwrap().rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + ui.px(40.0), r.y + r.h * 0.5)), true);
    let action = frame(&mut ui, &mut shell, Vec::new());
    assert!(matches!(action, Some(Action::UseLogin("codex", Some(n))) if n == "Work"));
    shell.use_login("codex", Some("Work".into()));
    settle(&mut ui, &mut shell);
    assert_eq!((value(&ui, "login:codex/Work").as_deref(), shell.config.login_key("codex:gpt-6").as_str()), (Some("in use"), "codex/Work"));
    assert_eq!(shell.ranking(), ["claude".to_string(), "codex".into(), format!("codex/{long}"), "codex/Work".into()]);
    let r = ui.access.iter().find(|a| a.key == format!("login:codex/{long}")).unwrap().rect;
    let cross = |ui: &mut Ui, shell: &mut Shell, double: bool| {
        (ui.input.cursor, ui.input.pressed, ui.input.double) = (Some(Vec2::new(r.x + r.w - ui.px(20.0), r.y + r.h * 0.5)), true, double);
        frame(ui, shell, Vec::new());
        shell.removing.is_some()
    };
    assert!(cross(&mut ui, &mut shell, false) && cross(&mut ui, &mut shell, true), "the second click of a double click still asks");
    assert!(!cross(&mut ui, &mut shell, false), "a click of its own removes it");
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..10).for_each(|_| settle(&mut ui, &mut shell));
    assert_eq!(value(&ui, "signin:kiro").as_deref(), Some("signed in, kiro student"));
}

#[test]
fn a_refused_login_name_stays_in_its_field() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], ..Config::default() });
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
    let p = shell.panels.last_mut().unwrap();
    p.adding = Some(login_rows::ADD);
    let input = p.input;
    ui.set_input(input, "NUL");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!((shell.panels.last().unwrap().adding, ui.inputs[input].text().as_str(), shell.notice_ok), (Some(login_rows::ADD), "NUL", false));
    assert!(shell.notice.as_deref().is_some_and(|n| n.contains("reserves the name NUL")));
}

#[test]
fn a_chat_on_another_login_is_offered_the_models_of_that_login() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], ..Config::default() });
    let ids = |l: &[&str]| l.iter().map(|m| m.to_string()).collect::<Vec<_>>();
    shell.learn_login("codex", &ids(&["codex:gpt-6"]), true);
    assert_eq!(shell.locked_on(Some("codex/Work"), "codex:gpt-6"), None, "nothing is locked before the login's models are known");
    shell.learn_login("codex/Work", &ids(&["codex:gpt-6", "codex:gpt-6-pro"]), true);
    shell.learn_login("copilot/Work", &ids(&["copilot:"]), true);
    assert_eq!(shell.locked_on(Some("codex/Work"), "codex:gpt-6-pro"), None);
    assert_eq!(shell.locked_on(None, "codex:gpt-6-pro").as_deref(), Some("Not on this login"));
    assert_eq!(shell.locked_on(Some("copilot/Work"), "copilot:gpt-6"), None, "a CLI that lists no models locks none");
    assert_eq!(shell.known_models("codex").len(), 3);
}

#[test]
fn a_used_up_login_moves_the_chat_to_the_next_free_one_and_leaves_the_others_alone() {
    use crate::accounts::{Account, State};
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], switch_login: true, ..Config::default() });
    let kinds = [(crate::accounts::DEFAULT, "Subscription"), ("Home", "Claude login"), ("Key", "API key"), ("Spare", "Codex login"), ("Work", "Codex login")];
    shell.accounts = (false, kinds.map(|(n, k)| Account { name: n.into(), kind: k.into() }).to_vec());
    for (key, pays) in [("claude", false), ("claude/Home", false), ("claude/Key", true), ("codex", false), ("codex/Spare", true), ("codex/Work", false)] {
        shell.login_states.lock().unwrap().insert(key.into(), State { signed: true, pays: Some(pays), plan: None });
    }
    let mut store = Store::default();
    let full = |at| vec![("5h".to_string(), Window { used: 1.0, resets_at: at })];
    for (id, model, key) in [("a", "codex:gpt-6", "codex"), ("b", "claude-opus-5-5", "claude")] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: model.into(), mode: String::new() });
        store.logins.insert(id.into(), key.into());
        store.apply(id, AgentEvent::Limited(Some(900)));
    }
    store.limits.insert("codex".into(), full(900));
    let next = |shell: &mut Shell, store: &Store, id: &str| shell.moves_to(store, store.get(id).unwrap(), 100);
    let (key, to) = next(&mut shell, &store, "a").unwrap();
    assert_eq!((key.as_str(), to.model.as_str(), to.account.as_deref()), ("codex/Work", "codex:gpt-6", Some("Work")), "the API key login is passed over");
    assert_eq!(next(&mut shell, &store, "b").unwrap().0, "claude/Home");
    let shown = shell.in_use(&store, store.get("a")).1;
    shell.config.use_login("codex", Some("Work"));
    assert_eq!((shown["codex"][0].1.used, shell.in_use(&store, None).1.get("codex")), (1.0, None), "the rings follow the login in use");
    store.limits.insert("codex/Work".into(), full(900));
    assert!(next(&mut shell, &store, "a").is_none(), "every login is used up, so the chat stops");
    let logged = |store: &mut Store, id: &str, used: f64| store.apply(id, AgentEvent::Windows(Window { used, resets_at: 900 }, Window { used: 0.1, resets_at: 900 }));
    store.apply("c", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: String::new() });
    store.logins.insert("c".into(), "claude/Home".into());
    logged(&mut store, "c", 1.0);
    logged(&mut store, "b", 0.2);
    assert_eq!((store.usage_of("claude").unwrap().five_hour.used, store.usage_of("claude/Home").unwrap().five_hour.used), (0.2, 1.0));
    assert!(next(&mut shell, &store, "b").is_none(), "only the API key is left, and Nova never takes that by itself");
    shell.config.switch_login = false;
    store.limits.clear();
    assert!(next(&mut shell, &store, "a").is_none(), "off, nothing moves");
}

#[test]
fn a_provider_row_is_on_off_or_offers_a_download() {
    let mut ui = Ui::new();
    let mut config = Config::default();
    config.providers = vec!["antigravity".into()];
    let mut shell = Shell::new(&mut ui, config);
    let at = |id: &str| PROVIDERS.iter().position(|p| p.id == id).unwrap();
    shell.clis = (f32::MAX, std::array::from_fn(|k| k == at("antigravity") || k == at("codex")));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let value = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).and_then(|a| a.value.clone()).unwrap_or_else(|| panic!("{key} is not on screen"));
    assert_eq!([value(&ui, "provider:antigravity"), value(&ui, "provider:codex"), value(&ui, "provider:qwen"), value(&ui, "provider:grok")], ["on", "off", "not installed", "not installed"]);
    assert!(matches!(click(&mut ui, &mut shell, "provider:antigravity"), Some(Action::Provider("antigravity"))));
}

#[test]
fn providers_settings_lists_ollama_and_takes_other_servers_by_web_address_only() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("local model server".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.access.iter().any(|a| a.key == "server:Ollama"));
    click(&mut ui, &mut shell, "server-add");
    frame(&mut ui, &mut shell, vec![Key::Text("file:///x".into())]);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.access.iter().any(|a| a.key == "account-field" && a.value.as_deref() == Some("file:///x")));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.config.servers.is_empty() && shell.notice.as_deref().is_some_and(|n| n.contains("http or https")));
    assert_eq!((model_label("local:Ollama/qwen3.5:9b"), locked("local:Ollama/qwen3.5:9b")), ("qwen3.5:9b (Ollama)".into(), None));
}

#[test]
fn providers_settings_has_the_limit_switch_off_and_a_ranking_that_moves() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], ..Config::default() });
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("runs out".into())]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone())).unwrap_or_else(|| panic!("{key} is not on screen"));
    assert_eq!(node(&ui, "limit-switch").1.as_deref(), Some("off"), "off by default");
    assert_eq!(node(&ui, "rank:claude").0, "1. Claude (subscription)");
    assert!(click(&mut ui, &mut shell, "limit-switch").is_none() && shell.config.switch_on_limit);
    ui.input.mods = winit::keyboard::ModifiersState::SHIFT;
    click(&mut ui, &mut shell, "rank-up:codex");
    ui.input.mods = winit::keyboard::ModifiersState::empty();
    assert_eq!(shell.config.provider_order.first().map(String::as_str), Some("codex"), "Shift and up moved Codex to the top");
    frame(&mut ui, &mut shell, Vec::new());
    assert_eq!(node(&ui, "rank:codex").0, "1. Codex");
}

#[test]
fn dispatch_from_phone_is_a_switch_in_new_agents_and_alt_d() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
    assert!(shell.config.dispatch.is_none() && shell.notice.as_deref().is_some_and(|n| n.starts_with("Choose a folder")), "no folder, nothing starts");
    shell.config.folder = Some(PathBuf::from("wsl://Ubuntu/home/joe"));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
    assert!(shell.config.dispatch.is_none(), "a remote folder is not served");
    let api = Path::new("work").join("api");
    shell.config.folder = Some(api.clone());
    assert!(!shell.more_items(0).iter().any(|m| m.1 == "dispatch"), "the More menu has no row for it");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    settle(&mut ui, &mut shell);
    ui.set_input(shell.search_input, "dispatch from phone");
    settle(&mut ui, &mut shell);
    let node = |ui: &Ui| ui.access.iter().find(|a| a.key == "dispatch").map(|a| (a.label.clone(), a.value.clone().unwrap_or_default())).unwrap();
    assert_eq!(node(&ui), ("Dispatch from phone, Off".into(), "off".into()));
    click(&mut ui, &mut shell, "dispatch");
    settle(&mut ui, &mut shell);
    assert_eq!(shell.config.dispatch.as_deref(), Some(api.as_path()));
    assert_eq!(node(&ui), ("Dispatch from phone, On in api".into(), "on".into()));
    assert!(shell.dispatch_words().1.contains("env_01DEMO run in api"));
    {
        let mut d = crate::dispatch::lock(&shell.dispatch[0]);
        (d.status, d.failed) = ("Down".into(), Some("the Claude CLI was not found.".into()));
    }
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui).0, "Dispatch from phone, Failed in api: the Claude CLI was not found");
    crate::dispatch::lock(&shell.dispatch[0]).failed = None;
    assert_eq!(shell.dispatch_words().0, "Starting in api");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
    assert!(shell.config.dispatch.is_none() && shell.dispatch.is_empty());

    shell.config.recent = vec![api.clone(), "wsl://Ubuntu/home/joe".into(), Path::new("work").join("web")];
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
    shell.remote_choose(remote_rows::Row::Reach, 1);
    settle(&mut ui, &mut shell);
    assert!(shell.config.dispatch_all && shell.dispatch.len() == 2, "every project on this computer gets a server");
    assert_eq!(node(&ui).0, "Dispatch from phone, On in 2 projects");
    shell.config.recent.push(Path::new("work").join("new"));
    crate::dispatch::lock(&shell.dispatch[1]).failed = Some("Workspace not trusted.".into());
    crate::dispatch::lock(&shell.dispatch[1]).status = "Stopped".into();
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui).0, "Dispatch from phone, On in 2 of 3 projects", "a new project joins, and one that fails is counted out");
    assert!(shell.dispatch_words().1.contains("web: Workspace not trusted"));
    shell.remote_choose(remote_rows::Row::Reach, 0);
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui).0, "Dispatch from phone, On in api");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
    assert!(shell.config.dispatch.is_none() && shell.dispatch.is_empty());
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    let store = Store::default();
    let view = View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
    let rows: Vec<String> = shell.commands(&ui, &view, 0, &[], false, "dispatch").into_iter().filter(|c| c.text.contains("Dispatch from phone")).map(|c| c.id).collect();
    assert_eq!(rows, ["key:dispatch"], "the palette lists it once");
}

#[test]
fn build_standards_are_one_switch_with_groups_and_targets_under_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    settle(&mut ui, &mut shell);
    ui.set_input(shell.search_input, "build standards");
    settle(&mut ui, &mut shell);
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    assert!(has(&ui, "standards") && has(&ui, "thread-eco") && has(&ui, "standards:spacing") && shell.config.standards().is_empty(), "coordinators use the rules by default, so they can be edited");
    click(&mut ui, &mut shell, "thread-eco");
    settle(&mut ui, &mut shell);
    assert!(!shell.config.thread_eco && has(&ui, "standards") && !has(&ui, "standards:spacing"), "both off shows only the switches");
    click(&mut ui, &mut shell, "standards");
    settle(&mut ui, &mut shell);
    for g in &crate::standards::GROUPS {
        assert!(has(&ui, &format!("standards:{}", g.id)) && has(&ui, &format!("standards-edit:{}", g.id)), "{}", g.name);
    }
    click(&mut ui, &mut shell, "standards:states");
    settle(&mut ui, &mut shell);
    assert_eq!(shell.config.standards_off, ["states"]);
    assert!(shell.config.standards().contains("Performance:") && !shell.config.standards().contains("States:"));
    click(&mut ui, &mut shell, "standards:states");
    assert!(shell.config.standards_off.is_empty(), "a second click brings the group back");
    ui.set_input(shell.search_input, "memory target");
    settle(&mut ui, &mut shell);
    let row = ui.access.iter().find(|a| a.label.starts_with("Memory target")).map(|a| a.key.clone()).expect("the target row");
    click(&mut ui, &mut shell, &row);
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Text("250".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.idle_memory, 250.0);
    assert!(shell.config.standards().contains("250 MB of memory"));
    for (typed, saved) in [("0.3", 0.3), (",", 0.3), ("-1,5x", 1.5)] {
        settle(&mut ui, &mut shell);
        if !has(&ui, "number-field") {
            click(&mut ui, &mut shell, &row);
            settle(&mut ui, &mut shell);
        }
        ui.set_input(shell.panels.iter().find(|p| p.typing.is_some()).expect("the field").input, "");
        frame(&mut ui, &mut shell, vec![Key::Text(typed.into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.idle_memory, saved, "{typed}");
    }
}

#[test]
fn typing_in_a_design_field_survives_keys_scrolling_tabs_and_reset() {
    let mut ui = Ui::new();
    let project = crate::config::Project { name: "api ".repeat(60), folder: std::env::temp_dir().join("nova-design-typing"), ..Default::default() };
    let folder = project.folder.clone();
    let mut shell = Shell::new(&mut ui, Config { projects: vec![project], ..Config::default() });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let key = |ui: &mut Ui, shell: &mut Shell, k: Key| drop(frame(ui, shell, vec![k]));
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key && a.rect.h > 0.0);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    ui.set_input(shell.search_input, "body font");
    settle(&mut ui, &mut shell);
    assert!(!has(&ui, "design-field:body_font") && has(&ui, "design"), "the search shows the switch while it is off");
    shell.config.design_on = true;
    shell.config.design[0] = "Inter".into();
    shell.toggle_projects(&mut ui);
    shell.panels.last_mut().unwrap().folder = Some(folder);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-tab:Design");
    settle(&mut ui, &mut shell);

    let row = Some("design-field:body_font".to_string());
    ui.ring = row.clone();
    click(&mut ui, &mut shell, "design-field:body_font");
    frame(&mut ui, &mut shell, Vec::new());
    ui.hold_ring();
    assert_eq!(ui.ring, None, "the ring waits while its row is typed in");
    key(&mut ui, &mut shell, Key::Named(NamedKey::Backspace));
    ui.hold_ring();
    assert_eq!(ui.ring, None);
    key(&mut ui, &mut shell, Key::Named(NamedKey::Enter));
    frame(&mut ui, &mut shell, Vec::new());
    ui.hold_ring();
    assert_eq!(ui.ring, row, "and comes back to it");

    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    key(&mut ui, &mut shell, Key::Text("Lora".into()));
    shell.panels.last_mut().unwrap().scroll = Scroll { pos: 900.0, target: 900.0, ..Scroll::default() };
    settle(&mut ui, &mut shell);
    assert!(!has(&ui, "number-field") && shell.config.projects[0].design[0] == "Lora");
    key(&mut ui, &mut shell, Key::Named(NamedKey::Escape));
    settle(&mut ui, &mut shell);
    assert!(shell.config.projects[0].design[0].is_empty() && has(&ui, "design-field:heading_font"), "Esc takes the typing back and shows the row");
    shell.panels.last_mut().unwrap().scroll = Scroll::default();
    settle(&mut ui, &mut shell);

    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    key(&mut ui, &mut shell, Key::Text("Lora".into()));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-design-reset");
    settle(&mut ui, &mut shell);
    assert!(!shell.config.projects[0].own_design(), "the open field does not write its text back");
    let undo = ui.access.iter().find(|a| a.key == "undo").expect("Undo").rect;
    assert!(undo.x + undo.w <= ui.size.x, "a long name leaves Undo on screen");
    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    key(&mut ui, &mut shell, Key::Shortcut("Ctrl+Z".into()));
    settle(&mut ui, &mut shell);
    assert_eq!(shell.config.projects[0].design[0], "Lora");

    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    key(&mut ui, &mut shell, Key::Text(" x".into()));
    for tab in ["Threads", "Design"] {
        click(&mut ui, &mut shell, &format!("project-tab:{tab}"));
        settle(&mut ui, &mut shell);
    }
    click(&mut ui, &mut shell, "project-design-reset");
    settle(&mut ui, &mut shell);
    key(&mut ui, &mut shell, Key::Shortcut("Ctrl+Z".into()));
    assert_eq!(shell.config.projects[0].design[0], "Lora x", "typing left on another tab does not hold Ctrl+Z");
}

#[test]
fn a_design_colour_is_kept_with_enter_and_never_by_the_click_that_opens_the_picker() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let (view, anchor) = (Rect::new(0.0, 0.0, 640.0, 380.0), Rect::new(300.0, 190.0, 28.0, 24.0));
    let draw = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, pressed: bool| {
        ui.begin(Vec2::new(view.w, view.h), 1.0, 0.016);
        (ui.input.keys, ui.input.pressed, ui.input.down) = (keys, pressed, pressed);
        ui.input.cursor = Some(Vec2::new(314.0, 202.0));
        shell.picker.iter_mut().for_each(|p| p.seen = true);
        shell.color_picker(ui, view, true);
    };
    let open = |shell: &mut Shell| shell.picker = Some(Picker { key: "design::4".into(), hsv: to_hsv(0xFF7A1A), start: 0xFF7A1A, anchor, seen: true, ..Picker::default() });
    open(&mut shell);
    draw(&mut ui, &mut shell, Vec::new(), true);
    let rect = shell.picker.as_ref().unwrap().rect;
    assert!(shell.config.design[4].is_empty() && (rect.x >= 328.0 || rect.x + rect.w <= 300.0), "{rect:?}");
    draw(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], false);
    assert_eq!(shell.config.design[4], "#FF7A1A");
    open(&mut shell);
    for _ in 0..60 {
        draw(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)], false);
    }
    assert_eq!(shell.config.design[4], "#000000");
    shell.config.design[4] = "hsl(24 100% 55%)".into();
    shell.picker.as_mut().unwrap().hsv = to_hsv(crate::design::rgb("hsl(24 100% 55%)").unwrap());
    draw(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], false);
    assert_eq!(shell.config.design[4], "hsl(24 100% 55%)", "Enter keeps the text when the colour is the same");
}

#[test]
fn the_design_system_is_typed_in_settings_and_a_project_overrides_and_resets_it() {
    use crate::design::NOTES;
    let mut ui = Ui::new();
    let project = crate::config::Project { name: "api".into(), folder: std::env::temp_dir().join("nova-design-card"), ..Default::default() };
    let mut shell = Shell::new(&mut ui, Config { projects: vec![project], ..Config::default() });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    let value = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).and_then(|a| a.value.clone()).unwrap_or_default();
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    settle(&mut ui, &mut shell);
    ui.set_input(shell.search_input, "design system");
    settle(&mut ui, &mut shell);
    assert!(has(&ui, "design") && !has(&ui, "design-field:body_font"), "off shows only the switch");
    click(&mut ui, &mut shell, "design");
    settle(&mut ui, &mut shell);
    shell.config.design[4] = "sunset".into();
    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Text("Inter".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    settle(&mut ui, &mut shell);
    assert_eq!(value(&ui, "design-field:heading_font"), "Inter");
    assert!(shell.config.design().contains("Heading font: Inter") && !shell.config.design().contains("sunset"));
    click(&mut ui, &mut shell, "design-field:heading_font");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Text(" Tight".into())]);
    assert_eq!(shell.config.design[0], "Inter Tight", "typing is kept as it goes");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(shell.config.design[0] == "Inter" && shell.open, "Esc takes back the typing and leaves the card open");
    ui.set_input(shell.search_input, "accent");
    settle(&mut ui, &mut shell);
    assert_eq!(value(&ui, "design-field:accent"), "sunset, Not a colour");
    click(&mut ui, &mut shell, "design-pick:accent");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    assert!(crate::design::rgb(&shell.config.design[4]).is_some());
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert_eq!(shell.config.design[4], "sunset", "Esc in the picker puts the old text back");
    settle(&mut ui, &mut shell);

    let folder = shell.config.projects[0].folder.clone();
    shell.toggle_projects(&mut ui);
    shell.panels.last_mut().unwrap().folder = Some(folder.clone());
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-tab:Design");
    settle(&mut ui, &mut shell);
    assert_eq!(value(&ui, "design-field:heading_font"), "Inter, Global");
    assert!(!has(&ui, "project-design-reset"));
    for (key, text) in [("file", "DESIGN.md"), ("heading_font", "Lora")] {
        click(&mut ui, &mut shell, &format!("design-field:{key}"));
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Text(text.into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        settle(&mut ui, &mut shell);
    }
    assert_eq!((value(&ui, "design-field:heading_font").as_str(), value(&ui, "design-field:file").as_str()), ("Lora", "DESIGN.md, Not found"));
    let said = Config { folder: Some(folder), ..shell.config.clone() }.design();
    assert!(said.contains("Heading font: Lora") && !said.contains("Design file"));
    click(&mut ui, &mut shell, "project-design-reset");
    settle(&mut ui, &mut shell);
    assert!(!shell.config.projects[0].own_design() && !shell.config.projects[0].design_off && value(&ui, "design-field:heading_font") == "Inter, Global");
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Z".into())]);
    assert_eq!(shell.config.projects[0].design[0], "Lora", "a reset can be taken back");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-design");
    settle(&mut ui, &mut shell);
    assert!(shell.config.projects[0].design_off && !has(&ui, "design-field:heading_font"));
    assert!(design_rows::tall(&ui, design_rows::Row::Field(NOTES)) > ui.px(ROW));
}

#[test]
fn remote_control_by_default_can_be_kept_to_some_folders() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let (api, web) = (Path::new("work").join("api"), Path::new("work").join("web"));
    shell.config.recent = vec![api.clone(), web.clone()];
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
    settle(&mut ui, &mut shell);
    ui.set_input(shell.search_input, "remote control");
    settle(&mut ui, &mut shell);
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    assert!(!shell.config.remote_default && !has(&ui, "remote-scope") && !has(&ui, "remote-add"));
    click(&mut ui, &mut shell, "remote-default");
    settle(&mut ui, &mut shell);
    assert!(shell.config.remote_default && has(&ui, "remote-scope") && !has(&ui, "remote-add"), "every folder, so there is no list");
    click(&mut ui, &mut shell, "remote-scope");
    settle(&mut ui, &mut shell);
    let only = ui.access.iter().find(|a| a.label.starts_with("Only these")).map(|a| a.key.clone()).expect("the dropdown is open");
    click(&mut ui, &mut shell, &only);
    settle(&mut ui, &mut shell);
    assert_eq!(shell.config.remote_scope, "only");
    for name in ["web", "api"] {
        click(&mut ui, &mut shell, "remote-add");
        settle(&mut ui, &mut shell);
        let row = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.starts_with(name)).map(|a| a.key.clone()).expect("recent folders are offered");
        click(&mut ui, &mut shell, &row);
        settle(&mut ui, &mut shell);
    }
    assert_eq!(shell.config.remote_folders, [web.clone(), api.clone()]);
    assert!(matches!(click(&mut ui, &mut shell, "remote-add"), Some(Action::AddRemoteFolder)), "nothing left to offer opens the picker");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "remote-folder:0");
    assert_eq!(shell.config.remote_folders, [api]);
    settle(&mut ui, &mut shell);
    assert!(shell.remote_offers() == [web], "a folder off the list is offered again");
}

#[test]
fn the_settings_card_keeps_one_size_on_every_tab_and_fades_out_whole() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    let mut sizes = Vec::new();
    for tab in 0..SETTINGS_TABS.len() {
        shell.settings_tab = tab;
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        sizes.push(shell.top().rect.h);
    }
    assert!(sizes.iter().all(|h| *h == sizes[0] && *h < 560.0), "a short tab leaves space and a long one scrolls: {sizes:?}");
    let names = SETTINGS_TABS.iter().map(|t| format!("settings-tab:{t}")).collect::<Vec<_>>();
    for (name, text) in names.iter().zip(SETTINGS_TABS) {
        let shown = ui.access.iter().find(|a| a.key == *name).unwrap().rect.w;
        assert!(shown >= ui.measure(text, ui.px(13.0), Font::Text), "{text} is cut off");
    }
    let spot = |key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect;
    let stops: Vec<Rect> = names.iter().map(|n| spot(n)).collect();
    assert!(stops.windows(2).all(|w| w[0].x == w[1].x && w[0].y + w[0].h <= w[1].y), "the sections stand in a column");
    let field = spot("settings-search");
    assert!(field.y == stops[0].y && field.x > stops[0].x + stops[0].w && field.x + field.w < shell.top().rect.x + shell.top().rect.w, "beside a search field over the rows");
    shell.settings_tab = 1;
    frame(&mut ui, &mut shell, Vec::new());
    let card = shell.top().rect;
    ui.input.cursor = Some(Vec2::new(card.x + card.w * 0.5, card.y + card.h * 0.5));
    ui.input.scroll = -100.0;
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    frame(&mut ui, &mut shell, Vec::new());
    let card = shell.top().rect;
    let inside = |q: &&crate::ui::Quad| card.contains(Vec2::new(q.rect[0] + q.rect[2] * 0.5, q.rect[1] + q.rect[3] * 0.5));
    let drawn = ui.quads.iter().filter(inside).count();
    assert!(shell.top().closing && drawn > 20, "{drawn} drawn, closing {}", shell.top().closing);
    assert!(ui.quads.iter().filter(inside).all(|q| q.params[3] < 0.9), "the rings round the chosen colours fade with the card");
}

#[test]
fn the_frame_rate_row_is_a_dropdown_that_sets_the_rate() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    shell.settings_tab = 1;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let row = ui.access.iter().find(|a| a.key == "toggle:1").expect("the frame rate row");
    assert_eq!((row.label.as_str(), row.value.as_deref()), ("Frame rate", Some("Adaptive")));
    click(&mut ui, &mut shell, "toggle:1");
    assert!(shell.top().menu.is_some(), "the row opens a menu of rates");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.frame_rate, "240");
}

#[test]
fn the_visual_tab_groups_the_look_and_star_density_is_a_dropdown_of_three() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    shell.settings_tab = 1;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let heads: Vec<&str> = ui.access.iter().filter_map(|a| a.key.strip_prefix("heading:")).collect();
    assert_eq!(heads[..3], ["Look", "Display", "Scene and bar"]);
    shell.panels.last_mut().unwrap().scroll.target = 120.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let key = |ui: &Ui, label: &str| ui.access.iter().find(|a| a.label == label && a.key.starts_with("toggle:")).map(|a| (a.key.clone(), a.value.clone().unwrap_or_default())).unwrap_or_else(|| panic!("{label} is not on screen"));
    let (blink, density) = (key(&ui, "Blinking stars"), key(&ui, "Star density"));
    assert_eq!((blink.1.as_str(), density.1.as_str(), shell.config.stars()), ("on", "Medium", 3000));
    assert!(matches!(click(&mut ui, &mut shell, &blink.0), Some(Action::Tray(TrayEvent::BlinkingStars))));
    let (space, strands) = (key(&ui, "Bend space under the pointer"), key(&ui, "Bend strands under the pointer"));
    assert_eq!((space.1.as_str(), strands.1.as_str()), ("on", "on"));
    assert!(matches!(click(&mut ui, &mut shell, &space.0), Some(Action::Tray(TrayEvent::BendSpace))));
    assert!(matches!(click(&mut ui, &mut shell, &strands.0), Some(Action::Tray(TrayEvent::BendStrands))));
    click(&mut ui, &mut shell, &density.0);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!((shell.config.star_density.as_str(), shell.config.stars()), ("high", 6000));
}

#[test]
fn the_terminal_shell_row_lists_found_shells_and_remembers_the_pick() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let row = ui.access.iter().find(|a| a.key == "shell").expect("the shell row");
    assert_eq!(row.value.as_deref(), crate::term::shells().iter().find(|s| s.1 == crate::term::chosen("")).map(|s| s.0));
    let editor = ui.access.iter().find(|a| a.key == "file-editor").expect("the editor row");
    assert_eq!((editor.label.as_str(), editor.value.as_deref()), ("Editor for file links", Some("System default")));
    click(&mut ui, &mut shell, "shell");
    assert!(shell.top().menu.is_some(), "the row opens a menu of shells");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    let (list, at) = (crate::term::shells(), crate::term::shells().iter().position(|s| s.1 == crate::term::chosen("")).unwrap());
    assert_eq!(shell.config.terminal_shell, list[(at + 1) % list.len()].1);
}
