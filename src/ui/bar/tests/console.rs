use super::*;

#[test]
fn focus_mode_drops_the_session_list_area_and_opening_the_list_leaves_focus_mode() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    settle(&mut ui, &mut shell);
    let (list, focus) = (shell.config.key("sessions").to_string(), shell.config.key("focus").to_string());
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut(list.clone())], &store, true);
    settle(&mut ui, &mut shell);
    assert!(shell.sessions.rect.is_some() && shell.sessions_top);
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut(focus)], &store, true);
    settle(&mut ui, &mut shell);
    assert!(shell.zoomed() && shell.sessions.rect.is_none() && !shell.sessions_top, "the hidden list leaves no area that swallows the pointer");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut(list)], &store, true);
    settle(&mut ui, &mut shell);
    assert!(!shell.zoomed() && shell.zoom.is_none() && shell.sessions.open && shell.sessions.rect.is_some(), "opening the list leaves focus mode and shows it");
}

#[test]
fn split_view_fills_three_columns_then_two_rows_and_reads_the_drop_zone() {
    let mut grid = Vec::new();
    let out: Vec<Option<String>> = (0..7).map(|i| place(&mut grid, format!("c{i}"))).collect();
    assert_eq!(grid, [["c0", "c3"], ["c1", "c4"], ["c2", "c6"]], "columns first, then a second row, then the last cell is replaced");
    assert_eq!(out[6].as_deref(), Some("c5"));
    assert!(out[..6].iter().all(Option::is_none));
    let cell = Rect::new(100.0, 100.0, 400.0, 200.0);
    let zone = |x: f32, y: f32| zone_at(cell, Vec2::new(x, y));
    assert_eq!((zone(300.0, 200.0), zone(120.0, 200.0), zone(480.0, 200.0), zone(300.0, 110.0), zone(300.0, 290.0)), (Vec2::ZERO, Vec2::NEG_X, Vec2::X, Vec2::NEG_Y, Vec2::Y));
    let two = vec![vec!["a".to_string()], vec!["b".to_string()]];
    assert_eq!(moved(&two, "c", "a", Vec2::Y).unwrap(), [vec!["a", "c"], vec!["b"]]);
    assert_eq!(moved(&two, "b", "a", Vec2::NEG_X).unwrap(), [["b"], ["a"]], "an open chat moves instead of doubling");
    assert_eq!(moved(&two, "c", "b", Vec2::ZERO).unwrap(), [["a"], ["c"]]);
    assert_eq!(moved(&two, "a", "b", Vec2::ZERO).unwrap(), [["b"], ["a"]], "an open chat dropped on the middle of another trades places with it");
    assert!(moved(&grid, "x", "c0", Vec2::X).is_err() && moved(&grid, "x", "c0", Vec2::Y).is_err(), "a full grid takes no more");
}

#[test]
fn console_docks_the_session_list_and_keeps_a_new_chat_prompt_open() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(shell.flat() && shell.covers_scene());
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    assert!(has(&ui, "chrome:sidebar") && !has(&ui, "sessions-new") && !has(&ui, "sessions-fold") && !has(&ui, "sessions-group"));
    assert!(shell.prompt_open() && shell.veil > 0.99, "with no chat open the prompt waits in the middle, as the whole view");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(shell.prompt_open(), "and Esc brings it straight back");
    let keys = vec![Key::Shortcut(shell.config.key("layout").into())];
    assert!(matches!(frame(&mut ui, &mut shell, keys), Some(Action::Tray(TrayEvent::Layout))));
}

#[test]
fn console_goes_back_and_forward_through_chats_and_reopens_a_closed_one() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b", "c"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
    }
    let step = |ui: &mut Ui, shell: &mut Shell, mods: winit::keyboard::ModifiersState, key: Option<Key>| {
        ui.input.mods = mods;
        frame_with(ui, shell, key.into_iter().collect(), &store, true);
        ui.input.mods = winit::keyboard::ModifiersState::empty();
        (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    };
    let (none, ctrl, alt) = (winit::keyboard::ModifiersState::empty(), winit::keyboard::ModifiersState::CONTROL, winit::keyboard::ModifiersState::ALT);
    step(&mut ui, &mut shell, none, None);
    for id in ["a", "b", "c"] {
        shell.open_aimed(&mut ui, id.into());
        step(&mut ui, &mut shell, none, None);
    }
    assert_eq!((shell.pane.as_deref(), shell.trail.join("")), (Some("c"), "abc".into()));
    let (left, right) = (Key::Named(NamedKey::ArrowLeft), Key::Named(NamedKey::ArrowRight));
    step(&mut ui, &mut shell, ctrl, Some(left.clone()));
    step(&mut ui, &mut shell, ctrl, Some(left.clone()));
    assert_eq!(shell.pane.as_deref(), Some("a"));
    step(&mut ui, &mut shell, ctrl, Some(right.clone()));
    assert_eq!((shell.pane.as_deref(), shell.trail.len()), (Some("b"), 3), "moving through the trail adds nothing to it");
    step(&mut ui, &mut shell, none, Some(Key::Text("two words".into())));
    step(&mut ui, &mut shell, ctrl, Some(right));
    assert_eq!(shell.pane.as_deref(), Some("b"), "with text in the box the arrows move by word");
    let button = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.rect)).unwrap();
    let (said, r) = button(&ui, "chrome:forward");
    assert_eq!(said, "Next chat · Ctrl+Right");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    ui.input.pressed = false;
    step(&mut ui, &mut shell, none, None);
    assert_eq!(shell.pane.as_deref(), Some("c"), "the button goes there all the same");
    shell.adopt = true;
    shell.open_aimed(&mut ui, "a".into());
    step(&mut ui, &mut shell, none, None);
    assert_eq!(shell.grid.concat(), ["c", "a"]);
    shell.panels.iter_mut().filter(|p| p.aim.as_deref() == Some("a")).for_each(|p| p.closing = true);
    step(&mut ui, &mut shell, none, None);
    assert_eq!((shell.grid.concat(), shell.shut.concat()), (vec!["c".to_string()], "a".into()));
    step(&mut ui, &mut shell, none, Some(Key::Shortcut("Ctrl+Shift+T".into())));
    assert_eq!((shell.grid.concat(), shell.shut.len()), (vec!["c".to_string(), "a".into()], 0), "it comes back beside the open chat");
    shell.binding = Some("back");
    shell.panels.push(Panel { settings: true, ..Panel::default() });
    shell.open = true;
    step(&mut ui, &mut shell, alt, Some(left));
    assert_eq!(shell.config.key("back"), "Alt+Left", "and a chord with an arrow can be set in Settings");
}

#[test]
fn a_folder_row_in_the_docked_list_starts_a_new_chat_in_that_folder() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
    let (add, row) = (at(&ui, "group-new:/work/api").unwrap(), at(&ui, "group:/work/api").unwrap());
    let asking = |shell: &Shell| shell.panels.iter().any(|p| p.aim.is_none() && !p.card() && !p.closing);
    assert!(!asking(&shell) && add.y >= row.y && add.x + add.w <= row.x + row.w + 1.0 && add.x > row.x + row.w - 40.0, "the + ends the folder's row: {add:?} {row:?}");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(add.x + add.w * 0.5, add.y + add.h * 0.5)), true);
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(asking(&shell) && shell.config.folder.as_deref() == Some(Path::new("/work/api")), "{:?}", shell.config.folder);
    assert!(at(&ui, "session:a").is_some(), "and the folder stays open");
}

#[test]
fn a_side_card_reaches_the_bottom_when_the_bar_fits_between_it_and_the_list() {
    let store = Store::default();
    let ends = |width: f32| {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        for i in 0..80 {
            ui.begin(Vec2::new(width, 800.0), 1.0, 0.016);
            if i == 40 {
                shell.toggle_dashboard(&mut ui);
            }
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
        let column = shell.column.expect("the card docks on the right");
        for (x, pressed, down) in [(column.x - 4.0, true, true), (column.x - 54.0, false, true), (column.x - 54.0, false, false)] {
            ui.begin(Vec2::new(width, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 400.0)), pressed, down);
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
        (column.y + column.h, column.x, shell.span, shell.bar_total, shell.widths[1])
    };
    let (bottom, x, span, total, dragged) = ends(2400.0);
    assert_eq!(dragged, COLUMN + 50.0, "the gap beside the card drags as soon as the card has opened");
    assert_eq!(bottom, 788.0, "a wide window gives the card the full height");
    assert!((span - total) * 0.5 > 308.0 && (span + total) * 0.5 < x, "and the bar sits between the list and the card: {span} {total} {x}");
    let narrow = ends(1000.0);
    assert!(narrow.0 < 740.0, "a narrow one ends it above the bar: {narrow:?}");
}

#[test]
fn the_session_list_makes_room_for_a_chat_beside_a_side_card_and_comes_back() {
    let store = crate::agents::demo::store();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let rest = |ui: &mut Ui, shell: &mut Shell, wide: f32| {
        for _ in 0..90 {
            ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
    };
    let sides = |shell: &Shell| shell.panels.iter().filter(|p| p.side() && !p.closing).count();
    rest(&mut ui, &mut shell, 750.0);
    shell.open_aimed(&mut ui, "demo-0".into());
    rest(&mut ui, &mut shell, 750.0);
    assert!(shell.sessions.open);
    for wide in [640.0, 750.0] {
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell, wide);
        let chat = shell.panels.iter().find(|p| p.aim.is_some()).unwrap().rect;
        assert!(!shell.sessions.open && sides(&shell) == 1 && chat.w >= 299.0, "{wide}: {chat:?}");
        assert!(chat.x + chat.w <= shell.side_cell("dashboard").unwrap().x);
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell, wide);
        assert!(shell.sessions.open && sides(&shell) == 0, "the list is back once the card closes");
    }
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell, 750.0);
    shell.sessions.open = true;
    rest(&mut ui, &mut shell, 750.0);
    assert!(shell.sessions.open && sides(&shell) == 0, "asking for the list closes the side card instead");
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell, 750.0);
    rest(&mut ui, &mut shell, 1600.0);
    assert!(shell.sessions.open && sides(&shell) == 1, "all three show once there is room");
}

#[test]
fn a_side_card_takes_the_new_chats_place_in_a_window_too_narrow_for_both() {
    let store = Store::default();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let rest = |ui: &mut Ui, shell: &mut Shell, wide: f32| {
        for _ in 0..60 {
            ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
    };
    let fresh = |shell: &Shell| shell.panels.iter().any(|p| p.fresh() && !p.closing);
    rest(&mut ui, &mut shell, 750.0);
    assert!(fresh(&shell));
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell, 750.0);
    assert!(!fresh(&shell) && shell.side_cell("dashboard").is_some());
    rest(&mut ui, &mut shell, 1600.0);
    assert!(fresh(&shell) && shell.side_cell("dashboard").is_some(), "both show once there is room");
    rest(&mut ui, &mut shell, 750.0);
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell, 750.0);
    assert!(!fresh(&shell));
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell, 750.0);
    assert!(fresh(&shell) && !shell.panels.iter().any(|p| p.side() && !p.closing), "closing the card leaves the new chat");
}

#[test]
fn the_cross_closes_any_stacked_side_card() {
    let store = Store::default();
    for first in ["dashboard", "notes"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let step = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>, down: bool| {
            ui.begin(Vec2::new(1600.0, 900.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, down, down);
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        (0..40).for_each(|_| step(&mut ui, &mut shell, None, false));
        shell.toggle_dashboard(&mut ui);
        (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
        shell.toggle_notes(&mut ui);
        (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
        let cell = shell.side_cell(first).unwrap();
        let cross = ui.access.iter().find(|a| a.label.starts_with("Close this") && cell.contains(Vec2::new(a.rect.x + 2.0, a.rect.y + 2.0))).unwrap().rect;
        let at = Vec2::new(cross.x + cross.w * 0.5, cross.y + cross.h * 0.5);
        step(&mut ui, &mut shell, Some(at), false);
        step(&mut ui, &mut shell, Some(at), true);
        step(&mut ui, &mut shell, Some(at), false);
        (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
        assert!(shell.side_cell(first).is_none() && shell.stack.len() == 1, "{first} closes: {:?}", shell.stack);
    }
}

#[test]
fn side_cards_stack_drag_their_gap_and_come_back_after_orbit() {
    let store = Store::default();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let step = |ui: &mut Ui, shell: &mut Shell, tall: f32, at: Option<Vec2>, pressed: bool, down: bool| {
        ui.begin(Vec2::new(1600.0, tall), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, pressed, down);
        shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    };
    let open = |shell: &Shell| shell.panels.iter().filter(|p| p.side() && !p.closing).count();
    (0..40).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    shell.toggle_dashboard(&mut ui);
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    assert!(shell.panels.iter().any(|p| p.fresh() && !p.closing), "the new chat prompt stays beside the card");
    let alone = shell.side_cell("dashboard").unwrap();
    shell.toggle_notes(&mut ui);
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    let cells = |shell: &Shell| (shell.side_cell("dashboard").unwrap(), shell.side_cell("notes").unwrap());
    let (a, b) = cells(&shell);
    assert!(open(&shell) == 2 && a.y == alone.y && (a.h - b.h).abs() <= 1.0 && b.y == a.y + a.h + 8.0 && b.y + b.h == alone.y + alone.h, "a second card goes below: {a:?} {b:?}");
    assert!(shell.panels.iter().filter(|p| p.side()).all(|p| p.rect.h <= a.h + 1.0));
    let gap = Vec2::new(a.x + 100.0, a.y + a.h + 4.0);
    step(&mut ui, &mut shell, 900.0, Some(gap), true, true);
    step(&mut ui, &mut shell, 900.0, Some(gap + Vec2::new(0.0, 90.0)), false, true);
    assert_eq!(shell.resize, Vec2::Y);
    step(&mut ui, &mut shell, 900.0, Some(gap + Vec2::new(0.0, 90.0)), false, false);
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    let (c, d) = cells(&shell);
    assert!((c.h - a.h - 90.0).abs() <= 1.0 && (b.h - d.h - 90.0).abs() <= 1.0, "the gap drags: {c:?} {d:?}");
    assert_eq!(shell.sessions.sides(), shell.stack, "and the heights are kept");
    shell.config.layout = "orbit".into();
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    assert_eq!(open(&shell), 1, "Orbit floats one of them");
    shell.config.layout = "console".into();
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    assert_eq!((open(&shell), cells(&shell)), (2, (c, d)));
    (0..60).for_each(|_| step(&mut ui, &mut shell, 420.0, None, false, false));
    assert_eq!((open(&shell), shell.side_cell("notes").is_some()), (1, true), "a short window keeps the newest");
    (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
    assert_eq!(shell.side_cell("notes").unwrap(), alone, "which takes the whole column");
}

#[test]
fn the_dashboard_lists_what_matters_opens_it_and_keeps_its_sections_in_order() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
    }
    for (a, (title, status)) in store.agents.iter_mut().zip([("Fix the login", Status::NeedsPermission), ("Write the docs", Status::Working)]) {
        (a.title, a.status) = (title.into(), status);
    }
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, click: Option<&str>| {
        let at = click.map(|key| ui.access.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("no {key}")).rect).map(|r| Vec2::new(r.x + 20.0, r.y + r.h * 0.5));
        for held in [at.is_some(), false].into_iter().take(1 + at.is_some() as usize) {
            ui.begin(Vec2::new(1600.0, 900.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down, ui.input.keys) = (at, held, held, if held || at.is_none() { keys.clone() } else { Vec::new() });
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
    };
    let rest = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| step(ui, shell, Vec::new(), None));
    rest(&mut ui, &mut shell);
    shell.toggle_dashboard(&mut ui);
    rest(&mut ui, &mut shell);
    let label = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| n.label.clone());
    assert!(label(&ui, "dash-needs:a").unwrap().starts_with("Fix the login: permission"));
    assert_eq!((label(&ui, "dash-agents:b").as_deref(), label(&ui, "dash-tasks:none").as_deref()), (Some("Write the docs, api"), Some("No background tasks running")));
    step(&mut ui, &mut shell, Vec::new(), Some("dash-edit"));
    rest(&mut ui, &mut shell);
    step(&mut ui, &mut shell, Vec::new(), Some("dash-show:notes"));
    step(&mut ui, &mut shell, Vec::new(), None);
    step(&mut ui, &mut shell, Vec::new(), Some("dash-up:agents"));
    assert_eq!(shell.config.dashboard, ["usage", "needs", "tasks", "agents", "schedules", "system", "updates"]);
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], None);
    rest(&mut ui, &mut shell);
    assert!(shell.top().dashboard && !shell.top().closing && label(&ui, "dash:notes").is_none(), "Esc leaves the editing, not the card");
    assert!(label(&ui, "dash:agents").is_some());
    step(&mut ui, &mut shell, Vec::new(), Some("dash-agents:b"));
    rest(&mut ui, &mut shell);
    assert_eq!(shell.top().aim.as_deref(), Some("b"), "an item opens its chat");
    assert!(shell.panels.iter().any(|p| p.dashboard && !p.closing), "and the dashboard stays beside it");
}

#[test]
fn console_keeps_the_message_box_in_the_bar_and_opens_it_on_a_click_or_a_key() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
    let run = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| (0..40).for_each(|i| drop(frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, &store, true)));
    run(&mut ui, &mut shell, Vec::new());
    let (bar, mic, icon) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap(), at(&ui, "compose").unwrap());
    assert!(!shell.compose && at(&ui, "bar:0").is_some() && bar.h == 40.0, "closed, it is an icon in the bar");
    assert!(mic.x > icon.x + icon.w - 1.0 && mic.x + mic.w < bar.x + bar.w && mic.y > bar.y && mic.y + mic.h < bar.y + bar.h, "with the microphone as the button after it: {mic:?} {icon:?} {bar:?}");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(icon.x + icon.w * 0.5, icon.y + icon.h * 0.5)), true);
    run(&mut ui, &mut shell, Vec::new());
    let (wide, mic) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap());
    assert!(shell.compose && at(&ui, "bar:0").is_none() && at(&ui, "compose").is_none() && wide.w > bar.w + 100.0, "a click opens it over the whole bar");
    assert!(mic.x + mic.w < wide.x + wide.w && mic.x > wide.x + wide.w - 90.0, "and the microphone rides its right end");
    let send = at(&ui, "send").unwrap();
    assert!(send.x >= mic.x + mic.w && send.x + send.w < wide.x + wide.w, "with the send button after it: {mic:?} {send:?} {wide:?}");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 300.0)), true);
    run(&mut ui, &mut shell, Vec::new());
    assert!(!shell.compose && at(&ui, "bar:0").is_some(), "a click elsewhere closes it");
    run(&mut ui, &mut shell, vec![Key::Text("h".into())]);
    assert!(shell.compose && ui.inputs[shell.panels.last().unwrap().input].text() == "h", "and typing opens it again with the key kept");
    let closed = at(&ui, "dictate").unwrap();
    run(&mut ui, &mut shell, vec![Key::Text("a long draft ".repeat(40))]);
    assert!(at(&ui, "dictate").unwrap().y < closed.y, "in the open box it stays on the first line");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 100.0)), true);
    run(&mut ui, &mut shell, Vec::new());
    let (bar, mic) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap());
    assert!(!shell.compose && mic.y > bar.y && mic.y + mic.h < bar.y + bar.h, "a draft of many lines leaves the microphone in the closed bar: {mic:?} {bar:?}");
    let input = shell.panels.last().unwrap().input;
    for (draft, images) in [("", 0), ("one line", 0), ("one\ntwo", 0), ("one\ntwo\nthree", 0), ("one line", 1), ("one\ntwo", 2)] {
        ui.set_input(input, draft);
        shell.panels.last_mut().unwrap().images = (0..images).map(|k| format!("shot{k}.png").into()).collect();
        run(&mut ui, &mut shell, Vec::new());
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 100.0)), true);
        run(&mut ui, &mut shell, Vec::new());
        let (Some(mic), Some(icon)) = (at(&ui, "dictate"), at(&ui, "compose")) else { panic!("{draft:?} with {images} images opened the box: {}", shell.compose) };
        let middle = |r: Rect| r.y + r.h * 0.5;
        assert!(!shell.compose && (middle(mic) - middle(icon)).abs() <= 1.0, "{draft:?} with {images} images: the microphone is level with the pencil: {mic:?} {icon:?}");
    }
}

#[test]
fn the_console_bar_leaves_no_microphone_gap_for_a_chat_that_takes_no_messages() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
    shell.open_aimed(&mut ui, "child".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let at = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
    let (bar, icon) = (shell.field.unwrap().0, at("compose").unwrap());
    assert!(at("dictate").is_none() && bar.x + bar.w - (icon.x + icon.w) < 8.0, "the pencil ends the bar: {icon:?} {bar:?}");
}

#[test]
fn a_subagent_pane_takes_typing_and_dictation_and_sends_through_the_main_agent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
    store.apply("child", AgentEvent::AgentId("a1b2".into()));
    shell.open_aimed(&mut ui, "child".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let prompt = ui.access.iter().find(|a| a.key == "prompt").unwrap();
    assert!(ui.access.iter().any(|a| a.key == "dictate") && prompt.label.starts_with("Message helper"), "{}", prompt.label);
    frame_with(&mut ui, &mut shell, vec![Key::Text("/go".into())], &store, true);
    assert!(shell.compose && shell.shown.is_empty(), "typing opens the box, and a slash is plain text here");
    let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && crate::agents::relay::shown(&text).as_deref() == Some("to helper: /go")));
}

#[test]
fn a_dropped_chat_lands_without_moving_the_open_pane_again() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    }
    shell.open_aimed(&mut ui, "a".into());
    let mut step = |shell: &mut Shell, at: Vec2, pressed: bool, down: bool| {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
        shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
        (shell.panels.iter().find(|p| p.aim.as_deref() == Some("a")).unwrap().rect, ui.access.iter().find(|n| n.key == "session:b").map(|n| n.rect))
    };
    let idle = Vec2::new(900.0, 20.0);
    let row = (0..60).map(|_| step(&mut shell, idle, false, false).1).last().flatten().expect("the row of b");
    let whole = shell.berths["a"].cell;
    let (from, edge) = (Vec2::new(row.x + 40.0, row.y + row.h * 0.5), Vec2::new(whole.x + whole.w - 20.0, whole.y + whole.h * 0.5));
    step(&mut shell, from, true, true);
    let aside = (0..60).map(|_| step(&mut shell, edge, false, true).0).last().unwrap();
    assert!(shell.ghost.is_some() && aside.w < whole.w * 0.6, "the pane makes room while the chat is held over its edge: {aside:?}");
    for f in 0..30 {
        let now = step(&mut shell, edge, false, false).0;
        assert!((now.x - aside.x).abs() < 1.0 && (now.w - aside.w).abs() < 1.0, "frame {f} after the drop moves the pane: {now:?} from {aside:?}");
    }
    assert_eq!(shell.grid, [["a"], ["b"]]);
}

#[test]
fn a_dragged_chat_shows_a_ghost_in_the_slot_it_will_take_and_each_pane_keeps_its_own_stats() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    }
    shell.open_aimed(&mut ui, "a".into());
    let run = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>| {
        for _ in 0..60 {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.cursor = at;
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
    };
    let pane = |shell: &Shell, id: &str| shell.panels.iter().find(|p| !p.closing && p.aim.as_deref() == Some(id)).unwrap().rect;
    run(&mut ui, &mut shell, None);
    let whole = shell.berths["a"].cell;
    let right = Some(Vec2::new(whole.x + whole.w - 20.0, whole.y + whole.h * 0.5));
    shell.sessions.drag = Some("b".into());
    run(&mut ui, &mut shell, right);
    let (ghost, aside) = (shell.ghost.expect("a ghost while dragging"), pane(&shell, "a"));
    assert!(ghost.x > whole.x + whole.w * 0.4 && ghost.x + ghost.w == whole.x + whole.w && aside.x + aside.w <= ghost.x, "the open pane moves aside for it: {ghost:?} {aside:?}");
    assert_eq!(shell.grid, [["a"]], "and nothing is placed before the drop");
    (shell.sessions.drag, shell.sessions.dropped) = (None, Some("b".into()));
    run(&mut ui, &mut shell, right);
    assert!(shell.ghost.is_none() && shell.grid == [["a"], ["b"]], "{:?}", shell.grid);
    let rows: Vec<Rect> = ui.access.iter().filter(|n| n.key.starts_with("stats")).map(|n| n.rect).collect();
    let inside = |row: &Rect, id: &str| pane(&shell, id).intersect(row) == *row;
    assert!(rows.len() == 2 && rows.iter().any(|r| inside(r, "a")) && rows.iter().any(|r| inside(r, "b")), "each pane holds its own stats row: {rows:?}");
    assert!(ui.quads.iter().any(|q| q.border[..3] == super::super::super::IN_USE[..3] && q.rect[0] == pane(&shell, "b").x), "the pane in use has a blue outline");
    shell.notice = Some("A column holds 2 chats".into());
    run(&mut ui, &mut shell, None);
    let said = ui.access.iter().find(|n| n.key == "notice").expect("the notice").rect;
    let plate = ui.quads.iter().rposition(|q| q.params[2] == 2.0 && q.rect[1] < said.y && q.rect[0] < said.x).expect("a plate behind the notice");
    let tile = ui.quads.iter().rposition(|q| q.rect[2] > 300.0 && q.rect[3] > 200.0).unwrap();
    assert!(plate > tile && said.y + said.h <= shell.field.unwrap().0.y, "the notice sits on its own plate over the panes and above the bar");
}

#[test]
fn a_pane_moves_by_its_title_and_fills_the_window_without_the_list_while_its_text_wraps_once() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply(id, AgentEvent::Text(crate::agents::Message { text: "Words that wrap. ".repeat(60), ..Default::default() }));
    }
    shell.open_aimed(&mut ui, "a".into());
    let mut step = |shell: &mut Shell, at: Option<Vec2>, pressed: bool, down: bool| {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, pressed, down);
        shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    };
    (0..60).for_each(|_| step(&mut shell, None, false, false));
    shell.sessions.dropped = Some("b".into());
    let c = shell.berths["a"].cell;
    step(&mut shell, Some(Vec2::new(c.x + c.w - 20.0, c.y + c.h * 0.5)), false, false);
    (0..60).for_each(|_| step(&mut shell, None, false, false));
    assert_eq!(shell.grid, [["a"], ["b"]]);
    let title = |shell: &Shell, id: &str| shell.panels.iter().find(|p| p.aim.as_deref() == Some(id)).map(|p| Vec2::new(p.handle.x + 10.0, p.handle.y + p.handle.h * 0.5)).unwrap();
    let from = title(&shell, "a");
    step(&mut shell, Some(from), true, true);
    step(&mut shell, Some(from + 2.0), false, true);
    assert!(shell.sessions.drag.is_none(), "a press that barely moves drags nothing");
    step(&mut shell, Some(from + 2.0), false, false);
    assert_eq!(shell.grid, [["a"], ["b"]]);
    for (zone, want) in [(0.95, [["b"], ["a"]]), (0.5, [["a"], ["b"]])] {
        let (from, over) = (title(&shell, "a"), shell.berths["b"].cell);
        let to = Vec2::new(over.x + over.w * if want[0] == ["b"] { zone } else { 1.0 - zone }, over.y + over.h * 0.5);
        step(&mut shell, Some(from), true, true);
        (0..30).for_each(|_| step(&mut shell, Some(to), false, true));
        assert!(shell.ghost.is_some(), "the slot it will take is outlined");
        step(&mut shell, Some(to), false, false);
        (0..60).for_each(|_| step(&mut shell, None, false, false));
        assert!(shell.grid == want && shell.berths.len() == 2, "{:?}", shell.grid);
    }
    for open in [false, true] {
        shell.sessions.open = open;
        let mut widths: Vec<f32> = Vec::new();
        for _ in 0..40 {
            step(&mut shell, None, false, false);
            widths.push(shell.panels.iter().find(|p| p.aim.as_deref() == Some("a")).unwrap().text_w);
        }
        widths.dedup();
        assert!(widths.len() <= 2, "the text wraps again once, not on every frame: {widths:?}");
        let (a, b) = (shell.berths["a"].cell, shell.berths["b"].cell);
        assert_eq!((a.x, b.x + b.w), (if open { 12.0 + SIDEBAR + 8.0 } else { 12.0 }, 1268.0), "the panes take the room the list leaves");
    }
}

#[test]
fn a_dragged_plus_places_a_new_chat_pane_that_becomes_the_chat_in_its_slot() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    let init = || AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() };
    store.apply("a", init());
    shell.open_aimed(&mut ui, "a".into());
    let step = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>, at: Option<Vec2>, pressed: bool, down: bool| {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.down, ui.input.keys) = (at, pressed, down, keys);
        let action = shell.build(ui, View { store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
        action
    };
    let rest = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..60).for_each(|_| drop(step(ui, shell, store, Vec::new(), None, false, false)));
    let drag = |ui: &mut Ui, shell: &mut Shell, store: &Store, x: f32| {
        let add = ui.access.iter().find(|n| n.key == "group-new:/work/api").map(|n| n.rect).unwrap();
        let cell = shell.berths["a"].cell;
        let to = Some(Vec2::new(cell.x + cell.w * x, cell.y + cell.h * 0.5));
        step(ui, shell, store, Vec::new(), Some(Vec2::new(add.x + 6.0, add.y + 6.0)), true, true);
        (0..30).for_each(|_| drop(step(ui, shell, store, Vec::new(), to, false, true)));
        assert!(shell.ghost.is_some() && shell.veil == 0.0, "the open chat stays and the slot is outlined");
        (0..2).for_each(|_| drop(step(ui, shell, store, Vec::new(), to, false, false)));
        rest(ui, shell, store);
    };
    rest(&mut ui, &mut shell, &store);
    drag(&mut ui, &mut shell, &store, 0.95);
    let empty = |shell: &Shell| shell.panels.iter().filter(|p| p.spot() == Some(FRESH) && !p.closing).count();
    assert_eq!((shell.grid.clone(), empty(&shell)), (vec![vec!["a".to_string()], vec![FRESH.to_string()]], 1));
    assert!(shell.veil == 0.0 && !shell.compose && shell.top().slotted && shell.config.folder.as_deref() == Some(Path::new("/work/api")));
    assert!(ui.access.iter().any(|n| n.key == "new-chat-close") && shell.sessions.grid() == [["a"]], "an empty pane is not kept for the next start");
    drag(&mut ui, &mut shell, &store, 0.05);
    assert_eq!((shell.grid.clone(), empty(&shell)), (vec![vec![FRESH.to_string()], vec!["a".to_string()]], 1), "a second drop moves the one empty pane");
    let cell = shell.berths[FRESH].cell;
    for key in ["prompt", "send", "dictate"] {
        let at = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap();
        assert!(at.intersect(&cell) == at && at.y + at.h < cell.y + cell.h, "{key} is inside the new pane: {at:?} {cell:?}");
    }
    assert!(!ui.access.iter().any(|n| n.key == "compose"), "the bar offers no second box");
    step(&mut ui, &mut shell, &store, vec![Key::Text("build it".into())], None, false, false);
    let sent = step(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)], None, false, false);
    assert!(matches!(sent, Some(Action::Launch(p)) if p == "build it"));
    rest(&mut ui, &mut shell, &store);
    assert_eq!(shell.berths[FRESH].cell.x, cell.x, "the slot waits for a chat that starts slowly");
    store.apply("b", init());
    shell.open_aimed_with(&mut ui, "b".into(), "");
    rest(&mut ui, &mut shell, &store);
    let now = shell.berths["b"].cell;
    assert!(shell.grid == [["b"], ["a"]] && (now.x, now.w) == (cell.x, cell.w), "the chat takes the slot: {:?}", shell.grid);
    store.apply("b2", init());
    shell.aim_at("b", "b2");
    rest(&mut ui, &mut shell, &store);
    assert_eq!(shell.grid, [["b2"], ["a"]], "a new session of the chat keeps the slot");
    shell.aim_at("b2", "b");
    rest(&mut ui, &mut shell, &store);
    drag(&mut ui, &mut shell, &store, 0.95);
    assert_eq!(shell.grid.len(), 3);
    step(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Escape)], None, false, false);
    rest(&mut ui, &mut shell, &store);
    assert!(shell.grid == [["b"], ["a"]] && empty(&shell) == 0, "Esc gives the room back: {:?}", shell.grid);
    (shell.grid, shell.restore, shell.grid_wait) = (vec![vec!["gone".into()], vec!["b".into()], vec!["a".into()]], vec!["gone".into()], 30.0);
    drag(&mut ui, &mut shell, &store, 0.95);
    assert!(shell.grid == [["b"], ["a"], [FRESH]] && shell.restore.is_empty(), "a saved chat that has not come back leaves its room: {:?}", shell.grid);
}

#[test]
fn the_preview_opens_beside_the_messages_and_its_divider_drags_while_the_text_wraps_once() {
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { text: "Words that wrap. ".repeat(60), ..Default::default() }));
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        shell.previews.page("a").started = true;
        let step = |ui: &mut Ui, shell: &mut Shell, wide: f32, key: &str, at: Option<Vec2>, down: bool| {
            ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
            ui.input.keys = if key.is_empty() { Vec::new() } else { vec![Key::Shortcut(key.into())] };
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, at.is_some() && down && !ui.input.down, down);
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| a.rect);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 1280.0, "", None, false));
        let before = shell.top().rect.w;
        let mut widths = Vec::new();
        for i in 0..60 {
            step(&mut ui, &mut shell, 1280.0, if i == 0 { "Ctrl+6" } else { "" }, None, false);
            widths.push(shell.top().text_w);
        }
        widths.dedup();
        assert!(widths.len() <= 3, "{layout}: {widths:?}");
        let (row, page, card) = (at(&ui, "row:0").expect("the messages stay"), at(&ui, "preview-address").unwrap(), shell.top().rect);
        assert!(row.x + row.w < page.x && page.x + page.w < card.x + card.w, "{layout}: {row:?} {page:?} {card:?}");
        assert!((layout == "orbit") == (card.w > before), "an Orbit card grows, a pane keeps its place");
        if let Some((_, to, _)) = shell.field {
            assert!(to.x >= card.x && to.x + to.w < page.x, "the message box sits under the messages: {to:?}");
        }
        let left = at(&ui, "preview-close").unwrap();
        let sash = Vec2::new(shell.top().rect.x + ui.px(CARD_GLASS).round() + ui.px(S24) + shell.top().text_w + 20.0 - ui.px(CARD_GLASS).round(), left.y + 100.0);
        let share = shell.config.preview_share;
        step(&mut ui, &mut shell, 1280.0, "", Some(sash), false);
        assert_eq!(shell.resize, Vec2::X, "{layout}: the divider shows the resize cursor");
        step(&mut ui, &mut shell, 1280.0, "", Some(sash), true);
        step(&mut ui, &mut shell, 1280.0, "", Some(sash - Vec2::new(100.0, 0.0)), true);
        assert!(shell.config.preview_share > share && shell.divide.is_some(), "{layout}");
        step(&mut ui, &mut shell, 1280.0, "", Some(sash - Vec2::new(2000.0, 0.0)), true);
        step(&mut ui, &mut shell, 1280.0, "", None, false);
        step(&mut ui, &mut shell, 1280.0, "", None, false);
        assert!(shell.divide.is_none() && (shell.top().text_w - SIDE_LEAST).abs() < 1.5, "{layout}: the messages keep their least width: {}", shell.top().text_w);
        step(&mut ui, &mut shell, 1280.0, "Ctrl+4", None, false);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 1280.0, "", None, false));
        assert!(shell.top().tab == 3 && at(&ui, "preview-address").is_some(), "{layout}: another view opens beside the page");
        step(&mut ui, &mut shell, 1280.0, "Ctrl+1", None, false);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 560.0, "", None, false));
        assert!(at(&ui, "preview-address").is_some() && at(&ui, "row:0").is_none(), "{layout}: a narrow card shows the page alone");
        step(&mut ui, &mut shell, 560.0, "Ctrl+1", None, false);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 560.0, "", None, false));
        assert!(at(&ui, "preview-address").is_none() && at(&ui, "row:0").is_some(), "{layout}: and goes back to the messages");
        step(&mut ui, &mut shell, 560.0, "Ctrl+6", None, false);
        step(&mut ui, &mut shell, 560.0, "", None, false);
        assert!(shell.previews.shows("a"));
        step(&mut ui, &mut shell, 560.0, "Ctrl+6", None, false);
        assert!(!shell.previews.shows("a"), "{layout}: the same key closes it");
    }
}

#[test]
fn the_chrome_view_opens_on_first_use_and_stays_closed_once_closed() {
    for layout in ["orbit", "console"] {
        let line = |store: &mut Store, v: Value| store.apply_line("a", &v);
        let act = |store: &mut Store, id: &str| {
            line(store, serde_json::json!({"type": "assistant", "message": {"id": id, "content": [{"type": "tool_use", "id": id, "name": "mcp__claude-in-chrome__computer", "input": {"action": "left_click"}}]}}));
            line(store, serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": [{"type": "text", "text": "Tab Context:\n- Executed on tabId: 1\n  tabId 1: \"Shop\" (\"https://shop.example/\")"}]}]}}));
        };
        let step = |ui: &mut Ui, shell: &mut Shell, store: &Store, wide: f32, key: &str, press: &str| {
            let spot = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
            let at = (!press.is_empty()).then(|| spot(ui, press).unwrap_or_else(|| panic!("{layout}: {press} is not on screen")));
            let mut done = None;
            for i in 0..60 {
                ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
                ui.input.keys = if i == 0 && !key.is_empty() { vec![Key::Shortcut(key.into())] } else { Vec::new() };
                (ui.input.cursor, ui.input.pressed) = (at, at.is_some() && i == 0);
                done = done.or(shell.build(ui, View { store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None }));
                ui.end();
            }
            done
        };
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key.split('@').next() == Some(key));
        let start = |store: &Store| {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            step(&mut ui, &mut shell, store, 1280.0, "", "");
            (ui, shell)
        };
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { text: "Hello".into(), ..Default::default() }));
        let (mut ui, mut shell) = start(&store);
        step(&mut ui, &mut shell, &store, 1280.0, "Ctrl+6", "");
        assert!(has(&ui, "preview-address") && !has(&ui, "aside:Chrome"), "{layout}: no switch before Chrome was used");
        step(&mut ui, &mut shell, &store, 1280.0, "Ctrl+6", "");

        act(&mut store, "t1");
        step(&mut ui, &mut shell, &store, 1280.0, "", "");
        assert!(shell.previews.shows("a") && has(&ui, "chrome-site") && has(&ui, "row:0"), "{layout}: it opens beside the messages by itself");
        assert!(ui.access.iter().any(|a| a.key.starts_with("chrome-doing") && a.label == "Clicking \u{b7} shop.example"), "{layout}");
        assert!(matches!(step(&mut ui, &mut shell, &store, 1280.0, "", "chrome-stop"), Some(Action::Stop(id)) if id == "a"), "{layout}");
        step(&mut ui, &mut shell, &store, 1280.0, "", "aside:Preview");
        assert!(has(&ui, "preview-address") && !has(&ui, "chrome-site"), "{layout}: the switch");
        step(&mut ui, &mut shell, &store, 1280.0, "", "aside:Chrome");
        step(&mut ui, &mut shell, &store, 1280.0, "", "chrome-close");
        act(&mut store, "t2");
        step(&mut ui, &mut shell, &store, 1280.0, "", "");
        assert!(!shell.previews.shows("a"), "{layout}: closed, it stays closed");
        step(&mut ui, &mut shell, &store, 1280.0, "", "card-preview");
        assert!(has(&ui, "chrome-site"), "{layout}: the globe opens it again");

        store.apply("a", AgentEvent::Status(Status::Waiting));
        let (_, shell) = start(&store);
        assert!(!shell.previews.shows("a"), "{layout}: an old chat that used Chrome does not open it");

        store.apply("a", AgentEvent::Status(Status::Working));
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        step(&mut ui, &mut shell, &store, 560.0, "", "");
        assert!(!shell.previews.shows("a") && has(&ui, "row:0"), "{layout}: no room for both");
    }
}

#[test]
fn the_simulator_view_shows_its_screen_beside_the_messages_and_lists_the_simulators() {
    let picture = std::env::temp_dir().join(format!("nova-phone-{}.png", std::process::id()));
    image::RgbImage::from_fn(60, 130, |x, y| image::Rgb([x as u8, y as u8, 90])).save(&picture).unwrap();
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { text: "Hello".into(), ..Default::default() }));
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        shell.previews.phones.demo(&picture);
        let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| a.rect);
        let step = |ui: &mut Ui, shell: &mut Shell, key: &str, press: &str, wanted: &str| {
            let spot = (!press.is_empty()).then(|| at(ui, press).map(|r| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)).unwrap_or_else(|| panic!("{layout}: {press} is not on screen")));
            for i in 0..400 {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                ui.input.keys = if i == 0 && !key.is_empty() { vec![Key::Shortcut(key.into())] } else { Vec::new() };
                (ui.input.cursor, ui.input.pressed) = (spot, spot.is_some() && i == 0);
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
                if i > 40 && at(ui, wanted).is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(if i > 40 { 5 } else { 0 }));
            }
            panic!("{layout}: {wanted} never came");
        };
        step(&mut ui, &mut shell, "", "", "card-preview");
        step(&mut ui, &mut shell, "Ctrl+6", "", "simulator-screen");
        let (screen, words) = (at(&ui, "simulator-screen").unwrap(), at(&ui, "row:0").expect("the messages stay"));
        assert!(words.x + words.w < screen.x && (screen.w / screen.h - 60.0 / 130.0).abs() < 0.01, "{layout}: {screen:?}");
        assert!(at(&ui, "simulator-home").is_some() && at(&ui, "simulator-off").is_some() && at(&ui, "chrome-site").is_none());
        step(&mut ui, &mut shell, "", "simulator-pick", "simulator:00000002-0000-0000-0000-000000000000");
        assert!(at(&ui, "simulator-screen").is_none(), "{layout}: the list takes the picture's place");
        step(&mut ui, &mut shell, "", "simulator:00000002-0000-0000-0000-000000000000", "simulator-start");
        assert!(at(&ui, "simulator-home").is_none(), "{layout}: nothing to press on one that is off");
        step(&mut ui, &mut shell, "", "simulator-start", "simulator-pick");
        assert!(at(&ui, "simulator-start").is_none(), "{layout}: it is starting");
        step(&mut ui, &mut shell, "", "aside:Preview", "preview-address");
        step(&mut ui, &mut shell, "", "aside:Simulator", "simulator-pick");
        step(&mut ui, &mut shell, "", "simulator-close", "row:0");
        assert!(!shell.previews.shows("a"));
    }
    _ = std::fs::remove_file(&picture);
}

#[cfg(windows)]
#[test]
fn a_new_preview_tab_takes_the_typing_and_the_strip_switches_closes_and_shares() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let page = shell.previews.page("a");
    (page.open, page.started) = (true, true);
    page.tab().state.borrow_mut().url = "https://example.com/first".into();
    let first = page.tab().id;
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        frame_with(ui, shell, Vec::new(), &store, true);
    };
    press(&mut ui, &mut shell, "preview-share");
    assert_eq!(shell.previews.page("a").shared, Some(first));
    press(&mut ui, &mut shell, "preview-tab-new");
    frame_with(&mut ui, &mut shell, vec![Key::Text("localhost:1".into())], &store, true);
    let prompt = ui.inputs[shell.top().input].text();
    let page = shell.previews.page("a");
    assert!(page.tabs.len() == 2 && page.tab().editing && prompt.is_empty(), "{prompt:?}");
    let (second, input) = (page.tab().id, page.tab().input.unwrap());
    assert_eq!(ui.inputs[input].text(), "localhost:1");
    press(&mut ui, &mut shell, &format!("preview-tab:{first}"));
    assert_eq!((shell.previews.page("a").tab().id, shell.previews.page("a").shared), (first, Some(first)));
    press(&mut ui, &mut shell, "preview-share");
    press(&mut ui, &mut shell, &format!("preview-tab-close:{first}"));
    let page = shell.previews.page("a");
    assert_eq!((page.tab().id, page.tabs.len(), page.shared), (second, 1, None));
}

#[test]
fn dragging_the_edge_of_the_docked_session_list_resizes_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let store = Store::default();
    let mut step = |shell: &mut Shell, x: f32, pressed: bool, down: bool| {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 400.0)), pressed, down);
        shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    };
    step(&mut shell, 304.0, false, false);
    assert_eq!((shell.widths[0], shell.resize), (SIDEBAR, Vec2::X), "the gap beside the list shows the resize cursor");
    step(&mut shell, 304.0, true, true);
    step(&mut shell, 364.0, false, true);
    step(&mut shell, 364.0, false, false);
    assert_eq!((shell.widths[0], shell.sash.is_none()), (SIDEBAR + 60.0, true));
    step(&mut shell, 364.0, true, true);
    step(&mut shell, 2000.0, false, true);
    assert_eq!(shell.widths[0], 1280.0 * 0.45, "and it stops short of half the window");
}

#[test]
fn a_new_install_chooses_its_layout_before_anything_else_takes_keys() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { first_run: true, ..Config::default() });
    frame(&mut ui, &mut shell, Vec::new());
    let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
    assert!(said(&ui, "layout:orbit").ends_with("selected") && !said(&ui, "layout:console").ends_with("selected"));
    frame(&mut ui, &mut shell, vec![Key::Text("/".into())]);
    assert!(!shell.prompt_open(), "nothing under the choice hears the keys");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight)]);
    assert!(shell.console() && shell.config.first_run, "the layout behind follows the tile in focus");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowLeft)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(!shell.console() && !shell.config.first_run);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(said(&ui, "layout:orbit").is_empty(), "and it is not asked again");
}

#[test]
fn panes_and_pins_outlast_a_switch_to_the_other_layout_and_back() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    let ids = ["a", "b", "c", "d", "e", "f", "g"];
    for id in ids {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "manual".into() });
    }
    let rest = |ui: &mut Ui, shell: &mut Shell| (0..90).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    let turn = |ui: &mut Ui, shell: &mut Shell, to: &str| {
        shell.config.layout = to.into();
        rest(ui, shell);
    };
    let sorted = |shell: &Shell| {
        let mut all = shell.aims();
        all.sort();
        all
    };
    shell.grid_loaded = true;
    for id in ["a", "b"] {
        shell.open_aimed(&mut ui, id.into());
        shell.pane = None;
        rest(&mut ui, &mut shell);
    }
    assert_eq!(shell.grid, [["a"], ["b"]]);
    turn(&mut ui, &mut shell, "orbit");
    shell.dismiss();
    rest(&mut ui, &mut shell);
    assert!(shell.aims().is_empty(), "a click on the scene closes the cards there");
    turn(&mut ui, &mut shell, "console");
    assert_eq!((shell.grid.clone(), sorted(&shell)), (vec![vec!["a".to_string()], vec!["b".to_string()]], vec!["a".to_string(), "b".to_string()]), "the panes are back in their places");
    turn(&mut ui, &mut shell, "orbit");
    shell.panels.iter_mut().find(|p| p.aim.as_deref() == Some("a")).unwrap().closing = true;
    turn(&mut ui, &mut shell, "console");
    assert_eq!(shell.grid, [["b"]], "a chat closed by hand stays closed");

    turn(&mut ui, &mut shell, "orbit");
    for id in ids {
        shell.open_aimed(&mut ui, id.into());
        shell.panels.last_mut().unwrap().pinned = true;
    }
    rest(&mut ui, &mut shell);
    turn(&mut ui, &mut shell, "console");
    assert_eq!((shell.grid.iter().flatten().count(), shell.sessions.pinned_chats().len()), (6, 7), "a full grid holds six, and all stay pinned");
    turn(&mut ui, &mut shell, "orbit");
    assert!(sorted(&shell) == ids && shell.panels.iter().all(|p| p.pinned), "{:?}", sorted(&shell));
}

#[test]
fn escape_closes_whichever_of_the_session_list_and_a_card_opened_last() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let (list, esc) = (|s: &Shell| vec![Key::Shortcut(s.config.key("sessions").into())], || vec![Key::Named(NamedKey::Escape)]);
    shell.toggle_settings(&mut ui);
    frame(&mut ui, &mut shell, Vec::new());
    let keys = list(&shell);
    frame(&mut ui, &mut shell, keys);
    assert!(shell.sessions.open && shell.sessions_top, "the list opened last draws on top");
    frame(&mut ui, &mut shell, esc());
    assert!(!shell.sessions.open && !shell.top().closing);
    frame(&mut ui, &mut shell, esc());
    assert!(shell.top().closing);
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let keys = list(&shell);
    frame(&mut ui, &mut shell, keys);
    shell.toggle_settings(&mut ui);
    frame(&mut ui, &mut shell, esc());
    assert!(shell.sessions.open && shell.top().closing, "the card opened after the list closes first");
    frame(&mut ui, &mut shell, esc());
    assert!(!shell.sessions.open);
}

#[test]
fn a_click_on_the_scene_closes_the_session_list_unless_it_is_pinned() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut click_away = |shell: &mut Shell| {
        let keys = vec![Key::Shortcut(shell.config.key("sessions").into())];
        frame(&mut ui, shell, keys);
        assert!(shell.sessions.open && shell.sessions.searching());
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(900.0, 300.0)), true);
        frame(&mut ui, shell, Vec::new());
        (ui.input.cursor, ui.input.pressed) = (None, false);
        (shell.sessions.open, shell.sessions.searching())
    };
    assert_eq!(click_away(&mut shell), (false, false));
    shell.sessions.pinned = true;
    assert_eq!(click_away(&mut shell), (true, false), "a pinned list stays open and only gives up the keys");
}

#[test]
fn a_console_pane_keeps_its_tile_while_one_chat_replaces_another() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    for id in ["a", "b", "c"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    }
    let tiles = |ui: &Ui| -> Vec<[f32; 2]> { ui.quads.iter().filter(|q| q.params[2] == 4.0 && q.rect[2] > 300.0 && q.rect[3] > 200.0).map(|q| [q.rect[3], q.params[3]]).collect() };
    shell.open_aimed(&mut ui, "a".into());
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let whole = tiles(&ui)[0][0];
    shell.open_aimed(&mut ui, "b".into());
    for f in 0..40 {
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(tiles(&ui).iter().any(|t| t[1] >= 0.999), "frame {f} of the switch dims the tile: {:?}", tiles(&ui));
        let gone: f32 = shell.panels.iter().map(|p| 1.0 - p.open_t).product();
        assert!(gone < 0.16, "frame {f} of the switch: the old chat fades faster than the new one shows, leaving {gone} of the pane bare");
    }
    shell.open_prompt(&mut ui, "");
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    shell.panels.last_mut().unwrap().closing = true;
    shell.open_aimed(&mut ui, "c".into());
    let mut least = 0.0;
    for f in 0..40 {
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let top = tiles(&ui).iter().map(|t| t[1]).fold(0.0, f32::max);
        assert!(top >= least - 1e-3 && tiles(&ui).iter().all(|t| t[0] == whole), "frame {f} after a new chat: the tile dims or changes height: {:?}", tiles(&ui));
        least = top;
    }
    assert!(least >= 0.999);
}
