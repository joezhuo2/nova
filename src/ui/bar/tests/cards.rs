use super::*;

#[test]
fn a_typed_password_shows_as_dots_and_reaches_no_config_notice_or_access_node() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { remotes: crate::agents::demo::remotes(), ..Config::default() });
    shell.repos.demo = Some(crate::agents::demo::repo());
    let _one = lock(&crate::remote::ASKING);
    crate::remote::demo_ask("password");
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    shell.open_remotes(&mut ui);
    settle(&mut ui, &mut shell);
    assert!(shell.top().remotes && ui.access.iter().any(|a| a.key == "ask-secret-field"), "the Remotes card shows the question");
    frame(&mut ui, &mut shell, vec![Key::Text("pw-7Qx".into())]);
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().all(|a| !a.label.contains("pw-7Qx") && !a.value.as_deref().unwrap_or("").contains("pw-7Qx")));
    assert!(ui.access.iter().any(|a| a.key == "ask-secret-field" && a.value.as_deref() == Some("6 characters")));
    assert!(!crate::config::render(&shell.config).contains("pw-7Qx") && !shell.notice.as_deref().unwrap_or("").contains("pw-7Qx"));
    click(&mut ui, &mut shell, "ask-secret-cancel");
    assert!(shell.secret.is_empty() && crate::remote::question().is_none_or(|q| q.target != "dev@devbox.local"));
    crate::remote::retry("dev@devbox.local");
}

#[test]
fn import_previous_sessions_opens_a_list_from_the_more_menu() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: Vec::new(), ..Config::default() });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:3:Code");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:import");
    settle(&mut ui, &mut shell);
    let said = |ui: &Ui| ui.access.iter().find(|a| a.key == "import-count").map(|a| a.label.clone()).unwrap_or_default();
    for _ in 0..200 {
        if said(&ui) == "No older sessions to import" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        drop(frame(&mut ui, &mut shell, Vec::new()));
    }
    assert!(shell.top().imports && said(&ui) == "No older sessions to import", "with no transcripts the card says so");
    assert!(!ui.access.iter().any(|a| a.key == "import-all"), "nothing to import, no Import all");

    let old = |i: usize| crate::agents::import::Old { id: format!("old-{i}"), provider: "codex", title: format!("Session {i}"), folder: "C:\\work".into(), home: "C:\\work".into(), by: None, hand: true, model: String::new(), when: std::time::SystemTime::now(), path: PathBuf::new() };
    shell.import = Some(Arc::new(Mutex::new(Some((0..10).map(old).collect()))));
    settle(&mut ui, &mut shell);
    assert_eq!(said(&ui), "10 older sessions");
    let mut next = click(&mut ui, &mut shell, "import-all");
    let mut got = Vec::new();
    for _ in 0..10 {
        if let Some(Action::ImportSome(some)) = next.take().or_else(|| frame(&mut ui, &mut shell, Vec::new())) {
            assert!(some.len() <= 4, "a few at a time");
            got.extend(some.into_iter().map(|o| o.id));
        }
    }
    assert_eq!(got, (0..10).map(|i| format!("old-{i}")).collect::<Vec<_>>(), "every session is imported once, in order");
}

#[test]
fn every_old_card_opens_as_a_tab_of_its_group_and_keeps_its_state_while_another_tab_shows() {
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), folder: Some("/work/api".into()), ..Config::default() });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let picked = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("group-tab:") && a.value.is_some()).map(|a| a.key.clone()).collect::<Vec<_>>();
        settle(&mut ui, &mut shell);
        for (g, group) in GROUPS.iter().enumerate() {
            for tab in group.tabs {
                shell.more_run(&mut ui, tab.0, None);
                settle(&mut ui, &mut shell);
                assert_eq!((shell.top().kind(), shell.top().group().map(|at| at.0)), (tab.0, Some(g)));
                assert_eq!(picked(&ui), [format!("group-tab:{}", tab.0)]);
                assert!(!shell.top().side() && shell.panels.iter().filter(|p| p.card()).count() == 1, "one centred card per group: {layout} {}", tab.0);
                assert!(shell.shows(tab.0) && shell.shows(group.id));
            }
            shell.more_run(&mut ui, group.id, None);
            settle(&mut ui, &mut shell);
            assert!(!shell.panels.iter().any(Panel::card), "the group's own row closes it");
            shell.more_run(&mut ui, group.id, None);
            settle(&mut ui, &mut shell);
            assert_eq!(shell.top().kind(), group.tabs.last().unwrap().0, "and opens it on the tab shown last");
            shell.more_run(&mut ui, group.tabs.last().unwrap().0, None);
            settle(&mut ui, &mut shell);
            assert!(!shell.panels.iter().any(Panel::card), "the shown tab's own hotkey closes the card");
        }
        shell.more_run(&mut ui, "rules", None);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "rules-add-add");
        ui.set_input(shell.top().input, "Bash(cargo test:*)");
        shell.panels.last_mut().unwrap().scroll.target = 7.0;
        let size = shell.top().rect;
        click(&mut ui, &mut shell, "group-tab:claude");
        settle(&mut ui, &mut shell);
        assert!(shell.top().claude && shell.top().adding.is_none() && shell.top().rect == size, "a tab does not move or resize the card");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+5".into())]);
        settle(&mut ui, &mut shell);
        assert!(shell.top().rules && shell.top().adding.is_some() && ui.inputs[shell.top().input].text() == "Bash(cargo test:*)", "what was being typed is still there");
        assert_eq!(shell.top().parked.len(), 1);
        shell.open_setup(&mut ui);
        shell.panels.last_mut().unwrap().folder = Some("ssh://box/work".into());
        shell.open_setup(&mut ui);
        assert!(shell.top().folder.is_none() && shell.top().parked.iter().all(|p| !p.setup), "Installation for another machine replaces the tab");
        let edited = |ui: &mut Ui| { let input = ui.new_input(); let mut f = FileView::open(ui, input, "a.md".into(), "a.md".into()); f.edited = true; f };
        shell.more_run(&mut ui, "memory", None);
        shell.panels.last_mut().unwrap().file = Some(edited(&mut ui));
        shell.more_run(&mut ui, "workflows", None);
        assert!(shell.top().workflows && shell.unsaved(), "an edited file in a tab behind still counts as unsaved");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert_eq!(shell.notice.as_deref(), Some("Closed without saving a.md"));
    }
}

#[test]
fn a_bar_pin_from_before_the_groups_opens_its_tab_and_the_group_s_row_unpins_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { bar_pins: ["skills", "setup", "gone"].map(String::from).to_vec(), ..Config::default() });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    let shown = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("pinned:")).map(|a| a.key.clone()).collect::<Vec<_>>();
    assert_eq!(shown(&ui), ["pinned:skills", "pinned:setup"]);
    for (pin, kind) in [("pinned:skills", "skills"), ("pinned:setup", "setup")] {
        click(&mut ui, &mut shell, pin);
        settle(&mut ui, &mut shell);
        assert_eq!(shell.top().kind(), kind);
    }
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    assert_eq!(ui.access.iter().filter(|a| a.key.starts_with("pin:") && a.label.starts_with("Unpin")).map(|a| a.key.as_str()).collect::<Vec<_>>(), ["pin:1:Library", "pin:2:Manage"]);
    click(&mut ui, &mut shell, "pin:1:Library");
    assert_eq!(shell.config.bar_pins, ["setup", "gone"]);
    click(&mut ui, &mut shell, "pin:1:Library");
    assert_eq!(shell.config.bar_pins, ["setup", "gone", "library"]);
}

#[test]
fn the_palette_finds_every_grouped_tab_by_the_card_s_old_name() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let old = [("Artifacts", "artifacts"), ("Skills", "skills"), ("Plugins", "plugins"), ("Connectors", "connectors"), ("Permission rules", "rules"), ("Claude Code settings", "claude"), ("Installation", "setup"), ("Import sessions", "import"), ("Devices", "devices"), ("Memory", "memory"), ("Background tasks", "tasks"), ("Scheduled prompts", "schedules"), ("Cloud session", "cloud"), ("Projects", "projects"), ("Workflows", "workflows"), ("Source control", "source"), ("Worktrees", "worktrees")];
    for (name, kind) in old {
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+K".into())]);
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Text(name.into())]);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == format!("menu:0:{name}")), "{name} comes first");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        settle(&mut ui, &mut shell);
        assert_eq!(shell.top().kind(), kind);
    }
}

#[test]
fn the_devices_tab_unfolds_one_device_and_offers_to_start_a_stopped_one() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    shell.more_run(&mut ui, "devices", None);
    settle(&mut ui, &mut shell);
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    assert!(shell.top().devices && has(&ui, "devices-head:0") && has(&ui, "device-check:wsl://Debian/~") && !has(&ui, "device-check:here"));
    click(&mut ui, &mut shell, "device:here");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "device-fact:here:2" && a.label.starts_with("Memory: ")));
    click(&mut ui, &mut shell, "device:here");
    settle(&mut ui, &mut shell);
    assert!(!has(&ui, "device-fact:here:2"));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    settle(&mut ui, &mut shell);
    assert!(has(&ui, "device-fact:here:0"), "the keyboard opens it too");
}

#[test]
fn source_control_lists_pulls_opens_their_page_and_chat_and_worktrees_ask_before_removing() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
    let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        action
    };
    let listed = |ui: &Ui, what: &str| ui.access.iter().filter(|a| a.key.starts_with(what) && !a.key.ends_with("-open-chat") && !a.key.ends_with("-open-on-github")).map(|a| a.key.clone()).collect::<Vec<_>>();
    shell.toggle_source(&mut ui);
    settle(&mut ui, &mut shell, &store);
    assert!(ui.access.iter().any(|a| a.key == "source-none"));
    let row = |repo: &str, number, at, chat: &str, state: &str| crate::pulls::Row { repo: repo.into(), number, at, chat: chat.into(), state: state.into(), home: "/work/api".into(), ..Default::default() };
    lock(&shell.code.pulls).rows = vec![row("joe/api", 3, 50, "a", "Open"), row("joe/web", 9, 20, "gone", "Merged"), row("joe/web", 4, 10, "", crate::pulls::GONE)];
    settle(&mut ui, &mut shell, &store);
    assert_eq!(listed(&ui, "pull:"), ["pull:joe/api#3", "pull:joe/web#9"], "one GitHub does not know is left out");
    press(&mut ui, &mut shell, &store, "source-sort:number");
    settle(&mut ui, &mut shell, &store);
    assert_eq!(listed(&ui, "pull:"), ["pull:joe/web#9", "pull:joe/api#3"]);
    press(&mut ui, &mut shell, &store, "source-sort:number");
    settle(&mut ui, &mut shell, &store);
    assert_eq!(listed(&ui, "pull:"), ["pull:joe/api#3", "pull:joe/web#9"], "a second click turns it around");
    press(&mut ui, &mut shell, &store, "pull:joe/api#3");
    assert!(ui.link.is_none() && shell.top().pull && shell.code.review.title() == "joe/api #3", "a pull request opens in Nova");
    settle(&mut ui, &mut shell, &store);
    assert!(["review-over", "review-title", "review-file:src/limits.rs", "review-agent", "review-finish"].iter().all(|k| ui.access.iter().any(|a| a.key == *k)));
    shell.toggle_source(&mut ui);
    settle(&mut ui, &mut shell, &store);
    assert!(matches!(press(&mut ui, &mut shell, &store, "pull:joe/web#9-open-chat"), Some(Action::Open(id)) if id == "gone"));
    shell.repos.demo = Some(crate::agents::demo::repo());
    shell.toggle_worktrees(&mut ui);
    settle(&mut ui, &mut shell, &store);
    let first = listed(&ui, "worktree:").into_iter().find(|k| k.ends_with("rate-limit")).unwrap();
    press(&mut ui, &mut shell, &store, &format!("{first}-remove-worktree"));
    settle(&mut ui, &mut shell, &store);
    assert!(ui.access.iter().any(|a| a.key == first && a.label.starts_with("Remove rate-limit?")), "the first click only asks");
    press(&mut ui, &mut shell, &store, &format!("{first}-keep"));
    settle(&mut ui, &mut shell, &store);
    assert!(ui.access.iter().any(|a| a.key == first && a.label.starts_with("rate-limit, 4 changes not committed")));
    press(&mut ui, &mut shell, &store, "worktrees-tidy");
    settle(&mut ui, &mut shell, &store);
    let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.starts_with(key)).map(|a| a.label.clone()).unwrap_or_default();
    assert!(said(&ui, "tidy:").contains("Goes: folder, branch fix/flaky-checkout, target, node_modules") && listed(&ui, "tidy:").len() == 3, "what goes comes first");
    assert!(said(&ui, "worktrees-tidy").starts_with("Remove 1") && listed(&ui, "worktree:").is_empty(), "it only asks");
    press(&mut ui, &mut shell, &store, "worktrees-tidy-cancel");
    settle(&mut ui, &mut shell, &store);
    assert!(said(&ui, "worktrees-tidy").starts_with("Clean up") && listed(&ui, "worktree:").contains(&first), "cancel brings the list back");
    shell.toggle_worktrees(&mut ui);
    shell.toggle_tasks(&mut ui);
    settle(&mut ui, &mut shell, &store);
    assert!(!ui.access.iter().any(|a| a.key.starts_with("queue")), "nothing runs, nothing is shown");
    let place = |i: u64| crate::joint::queue::Place { chat: format!("c{i}"), title: format!("Chat {i}"), what: "cargo test".into(), limit: 1200, asked: i, began: (i < 2) as u64, ..Default::default() };
    shell.joint.shared.list.lock().unwrap().0 = (0..200).map(place).collect();
    settle(&mut ui, &mut shell, &store);
    assert_eq!(said(&ui, "queue-head"), "Heavy commands · 2 running · 198 waiting");
    assert!(said(&ui, "queue:c2").ends_with("Chat 2, number 1 in line") && said(&ui, "queue-more").ends_with(" more"));
}

#[test]
fn the_artifacts_tab_lists_what_agents_made_and_opens_a_chat() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    shell.toggle_artifacts(&mut ui);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(ui.access.iter().any(|a| a.key == "artifacts-none"));
    for (id, at) in [("old", 1), ("new", 2)] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
        store.apply(id, AgentEvent::Title(format!("Chat {id}")));
        store.agents.iter_mut().find(|a| a.id == id).unwrap().made = vec![crate::artifacts::Made { path: format!("https://claude.ai/artifact/{id}"), at, title: format!("Page {id}"), ..Default::default() }].into();
    }
    ui.time += 3.0;
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let rows: Vec<&str> = ui.access.iter().filter(|a| a.key.starts_with("artifacts-chat:")).map(|a| a.key.as_str()).collect();
    assert_eq!(rows, ["artifacts-chat:new", "artifacts-chat:old"], "newest first");
    assert!(ui.access.iter().any(|a| a.key == "made:new:0:card" && a.label.starts_with("Page new")));
    store.agents.iter_mut().find(|a| a.id == "old").unwrap().made = vec![crate::artifacts::Made { path: "/work/Alpha.pdf".into(), at: 1, ..Default::default() }].into();
    ui.time += 3.0;
    let next = |ui: &mut Ui, shell: &mut Shell| {
        let r = ui.access.iter().find(|a| a.key == "library-sort").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        ui.access.iter().filter(|a| a.key.starts_with("artifacts-") || a.key.ends_with(":card")).map(|a| a.key.clone()).collect::<Vec<_>>()
    };
    assert_eq!(next(&mut ui, &mut shell), ["made:old:0:card", "made:new:0:card"], "by name in one list, without the chats");
    assert_eq!(next(&mut ui, &mut shell), ["artifacts-type:PDF", "made:old:0:card", "artifacts-type:Pages on claude.ai", "made:new:0:card"], "by type under a heading each");
    next(&mut ui, &mut shell);
    let r = ui.access.iter().find(|a| a.key == "artifacts-chat:old").unwrap().rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    ui.input.pressed = false;
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(shell.showing(), Some("old"));
}

#[test]
fn the_library_search_covers_every_section_or_only_the_open_tab() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    store.agents[0].made = vec![crate::artifacts::Made { path: "/work/Docs plan.pdf".into(), ..Default::default() }].into();
    shell.toggle_artifacts(&mut ui);
    let run = |ui: &mut Ui, shell: &mut Shell, key: Key| {
        frame_with(ui, shell, vec![key], &store, true);
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    };
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("{key} is not on screen")).rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    };
    let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    let heads = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("library-head:")).map(|a| a.label.clone()).collect::<Vec<_>>();
    run(&mut ui, &mut shell, Key::Shortcut("Ctrl+F".into()));
    run(&mut ui, &mut shell, Key::Text("DOCS".into()));
    lock(&shell.skills).markets = None;
    run(&mut ui, &mut shell, Key::Named(NamedKey::Tab));
    assert_eq!(heads(&ui), ["Artifacts, 1 result", "Plugins, 0 results", "Connectors, 1 result"]);
    assert!(on(&ui, "library-note:plugins") && on(&ui, "library:connectors:docs"), "a list that is still loading says so");
    lock(&shell.skills).markets = Some(Ok(vec![crate::agents::skills::Market { name: "m".into(), source: "o/r".into(), plugins: vec![("scribe".into(), "Writes docs".into())] }]));
    run(&mut ui, &mut shell, Key::Named(NamedKey::Tab));
    assert!(heads(&ui).contains(&"Plugins, 1 result".into()) && on(&ui, "library:plugins:scribe@m"), "it joins the results when it arrives, matched by its description: {:?}", heads(&ui));
    press(&mut ui, &mut shell, "library-head:connectors");
    assert_eq!((shell.top().connectors, heads(&ui)), (true, vec!["Connectors, 1 result".to_string()]), "a heading goes to its tab with the same words");
    press(&mut ui, &mut shell, "library-scope:All");
    assert_eq!(heads(&ui).len(), 3);
    press(&mut ui, &mut shell, "group-tab:connectors");
    assert_eq!(heads(&ui).len(), 1, "so does a click on the tab, the open one too");
    run(&mut ui, &mut shell, Key::Named(NamedKey::ArrowDown));
    run(&mut ui, &mut shell, Key::Named(NamedKey::Enter));
    assert!(shell.library_query(&ui).is_empty() && shell.connectors.lock().unwrap().open.as_deref() == Some("docs") && on(&ui, "mcp:docs"), "Enter opens the server in its own list");
    run(&mut ui, &mut shell, Key::Shortcut("Ctrl+F".into()));
    run(&mut ui, &mut shell, Key::Text("zzzz".into()));
    assert!(on(&ui, "library-none") && heads(&ui).is_empty());
    run(&mut ui, &mut shell, Key::Named(NamedKey::Escape));
    assert!(shell.library_query(&ui).is_empty() && shell.top().connectors && !shell.top().closing, "Esc clears the words first");
    run(&mut ui, &mut shell, Key::Named(NamedKey::Escape));
    assert!(!shell.prompt_open(), "then closes the card");
}

#[cfg(windows)]
#[test]
fn a_document_in_the_library_opens_in_its_chats_preview_tab() {
    let doc = std::env::temp_dir().join(format!("nova-library-{}.docx", std::process::id()));
    std::fs::write(&doc, "x").unwrap();
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        for (id, path) in [("a", doc.display().to_string()), ("gone", "/work/lost.pdf".into())] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
            store.agents.iter_mut().find(|a| a.id == id).unwrap().made = vec![crate::artifacts::Made { path, ..Default::default() }].into();
        }
        shell.toggle_artifacts(&mut ui);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).unwrap().rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), store, true);
            ui.input.pressed = false;
            frame_with(ui, shell, Vec::new(), store, true);
        };
        press(&mut ui, &mut shell, &store, "made:gone:0:card");
        assert!(shell.top().artifacts, "a missing file opens nothing");
        store.agents.retain(|a| a.id != "gone");
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(!ui.access.iter().any(|a| a.key.starts_with("made:gone")), "a chat that is gone takes its cards along");
        press(&mut ui, &mut shell, &store, "made:a:0:card");
        let file = shell.previews.page("a").tab().file.clone();
        assert_eq!((shell.showing(), shell.previews.shows("a"), file.as_deref()), (Some("a"), true, Some(doc.as_path())), "{layout}");
    }
    _ = std::fs::remove_file(&doc);
}

#[test]
fn the_close_keys_close_the_card_in_focus_or_every_card() {
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let open = |shell: &Shell| shell.panels.iter().filter(|p| !p.closing && !p.fresh()).map(|p| (p.kind(), p.aim.clone().unwrap_or_default())).collect::<Vec<_>>();
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().pinned = true;
        settle(&mut ui, &mut shell);
        shell.more_run(&mut ui, "manage", None);
        settle(&mut ui, &mut shell);
        assert_eq!(open(&shell), [("", "a".to_string()), ("tasks", String::new())]);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+W".into())], &store, true);
        assert_eq!(open(&shell), [("", "a".to_string())], "{layout}: the card on top goes first");
        shell.more_run(&mut ui, "manage", None);
        settle(&mut ui, &mut shell);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+W".into())], &store, true);
        assert!(open(&shell).is_empty(), "{layout}: a pinned chat closes too");
    }
}

#[test]
fn a_group_card_has_a_close_button_and_lines_beside_its_tabs() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame(ui, shell, Vec::new())));
    for id in ["library", "manage", "code"] {
        shell.more_run(&mut ui, id, None);
        settle(&mut ui, &mut shell);
        let at = |key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect;
        let (pin, close, title) = (at("pin"), at("card-close"), at("group-title"));
        assert!(close.x > pin.x + pin.w && close.x + close.w <= shell.top().rect.x + shell.top().rect.w);
        let hair = |q: &&crate::ui::Quad| q.color == crate::ui::HAIR;
        let lines: Vec<[f32; 4]> = ui.quads.iter().filter(hair).map(|q| q.rect).collect();
        assert!(lines.iter().any(|r| r[3] <= 2.0 && r[1] >= title.y + title.h - 1.0 && r[2] > shell.top().rect.w * 0.9), "{id}: {lines:?}");
        let rail = ui.access.iter().filter(|a| a.key.starts_with("group-tab:")).map(|a| a.rect.x + a.rect.w).fold(0.0, f32::max);
        assert!(lines.iter().any(|r| r[2] <= 2.0 && r[0] > rail && r[3] > 100.0), "{id}: {lines:?}");
        click(&mut ui, &mut shell, "card-close");
        settle(&mut ui, &mut shell);
        assert!(!shell.panels.iter().any(Panel::card));
    }
}

#[test]
fn the_more_menu_opens_background_tasks_and_the_clock_lists_schedules_soonest_first() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    assert!(!ui.access.iter().any(|a| a.key == "tasks" || a.key == "claude-settings"), "both moved off the bar");
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    assert!(!ui.access.iter().any(|a| a.key.ends_with(":Claude Code settings") || a.key.ends_with(":Background tasks")), "single cards left the menu");
    click(&mut ui, &mut shell, "menu:2:Manage");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:tasks");
    settle(&mut ui, &mut shell);
    assert!(shell.top().tasks && shell.prompt_open());
    settle(&mut ui, &mut shell);
    assert!(shell.more.is_none(), "the menu closes after a pick");
    assert!(!ui.access.iter().any(|a| a.key == "schedules"), "the clock moved off the bar too");
    click(&mut ui, &mut shell, "group-tab:schedules");
    settle(&mut ui, &mut shell);
    assert!(shell.top().schedules && ui.access.iter().any(|a| a.key == "schedules-none"));
    let at = |prompt: &str, next| crate::schedule::Schedule { when: crate::schedule::When::Every(1800), prompt: prompt.into(), folder: None, model: "claude-haiku-5-5".into(), effort: "low".into(), mode: "auto".into(), next, chat: None, title: String::new(), failed: None, waiting: None, queued: false, stall: None, news: String::new() };
    shell.config.schedules = vec![at("later", u64::MAX), at("sooner", 0)];
    settle(&mut ui, &mut shell);
    let rows: Vec<&str> = ui.access.iter().filter(|a| a.key.starts_with("schedule:")).map(|a| a.key.as_str()).collect();
    assert_eq!(rows, ["schedule:1", "schedule:0"]);
    click(&mut ui, &mut shell, "remove-schedule:1");
    assert_eq!(shell.config.schedules, [at("later", u64::MAX)]);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Z".into())]);
    assert_eq!(shell.config.schedules, [at("later", u64::MAX), at("sooner", 0)], "Ctrl+Z puts a removed schedule back in its place");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "remove-schedule:0");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "undo");
    assert_eq!((shell.config.schedules.len(), shell.notice.as_deref()), (2, Some("Put back the schedule")), "and so does the Undo on its notice");
}

#[test]
fn a_schedule_picks_its_chat_from_a_menu_and_opens_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-haiku-5-5".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Title("Fix the build".into()));
    store.apply("a", AgentEvent::Status(Status::Waiting));
    shell.config.schedules = vec![crate::schedule::Schedule { when: crate::schedule::When::Every(1800), prompt: "go".into(), folder: None, model: "claude-haiku-5-5".into(), effort: "low".into(), mode: "auto".into(), next: u64::MAX, chat: None, title: String::new(), failed: None, waiting: None, queued: false, stall: None, news: String::new() }];
    shell.open_aimed(&mut ui, "a".into());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    settle(&mut ui, &mut shell);
    shell.toggle_schedules(&mut ui);
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        settle(ui, shell);
        let r = ui.access.iter().rfind(|a| a.key.starts_with(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        action
    };
    press(&mut ui, &mut shell, "schedule-chat:0");
    press(&mut ui, &mut shell, "menu:2:Continue this chat");
    assert_eq!((shell.config.schedules[0].bound(), shell.config.schedules[0].title.as_str()), (Some("a"), "Fix the build"));
    shell.config.schedules[0].failed = Some("gone".into());
    press(&mut ui, &mut shell, "retry-schedule:0");
    assert!(shell.config.schedules[0].failed.is_none() && shell.config.schedules[0].waiting.is_some(), "Try again runs it now");
    assert!(matches!(press(&mut ui, &mut shell, "schedule:0"), Some(Action::Open(id)) if id == "a"));
    press(&mut ui, &mut shell, "schedule-chat:0");
    press(&mut ui, &mut shell, "menu:1:Keep one chat");
    assert_eq!((shell.config.schedules[0].chat.as_deref(), shell.config.schedules[0].bound()), (Some(""), None), "the next run starts the chat it keeps");
    shell.config.schedules[0].aim(Some(("a".into(), "Fix the build".into())));
    shell.config.schedules[0].failed = Some("gone".into());
    settle(&mut ui, &mut shell);
    let r = ui.access.iter().find(|a| a.key == "retry-schedule:0").unwrap().rect;
    for n in 1..=2 {
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        assert!(frame_with(&mut ui, &mut shell, Vec::new(), &store, true).is_none() && shell.config.schedules[0].failed.is_none(), "click {n} on Try again opens nothing");
        ui.input.pressed = false;
    }
    press(&mut ui, &mut shell, "remove-schedule:0");
    shell.relink_undo("b", "c");
    shell.relink_undo("a", "a2");
    shell.take_back(&mut ui);
    assert_eq!(shell.config.schedules[0].bound(), Some("a2"), "Undo after a rewind follows the chat");
    shell.queue_once("a", "go");
    shell.queue_once("a", "go");
    assert!(shell.queue_holds("a", "go"));
    assert!(matches!(shell.next_queued(&store), Some(Action::Send(id, text)) if id == "a" && text == "go") && !shell.has_queued("a"), "sent once");
}

#[test]
fn the_more_menu_opens_connectors_with_each_server_state_and_the_browse_list() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:1:Library");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:connectors");
    settle(&mut ui, &mut shell);
    assert!(shell.top().connectors && shell.prompt_open());
    settle(&mut ui, &mut shell);
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone()));
    assert!(node(&ui, "mcp:linear").is_some_and(|n| n.0.contains("needs sign-in")) && node(&ui, "mcp-login:linear").is_some());
    assert_eq!(node(&ui, "mcp-switch:context7").and_then(|n| n.1).as_deref(), Some("off"));
    assert!(node(&ui, "mcp-remove:docs").is_some() && node(&ui, "mcp-remove:claude.ai Gmail").is_none(), "only servers the user added can be removed");
    assert!(node(&ui, "mcp-get:notion").is_none() && node(&ui, "mcp-search").is_none(), "Active lists only the servers");
    click(&mut ui, &mut shell, "mcp-switch:context7");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"), "the switch asks the CLI, which the demo never runs");
    shell.notice = None;
    click(&mut ui, &mut shell, "mcp-remove:docs");
    assert!(shell.removing.as_ref().is_some_and(|r| r.0 == "mcp:docs"), "the first click asks again");
    click(&mut ui, &mut shell, "mcp-remove:docs");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
    click(&mut ui, &mut shell, "mcp-section:Browse");
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "mcp-get:notion").is_some() && node(&ui, "mcp-get:gmail").is_none() && node(&ui, "mcp:linear").is_none(), "browse skips what is already there");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)])));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.library.typing && shell.library.here, "the arrows end on the search row and Enter goes to the card's search box");
    frame(&mut ui, &mut shell, vec![Key::Text("notion".into())]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "library-online:connectors");
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "mcp-searched").is_some_and(|n| n.0 == "The demo searches nothing"), "the demo never asks the registry");
}

#[test]
fn connectors_share_a_server_with_every_cli_only_once_the_setting_is_on() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "antigravity".into()], ..Config::default() });
    assert!(!Config::default().share, "off by default");
    shell.repos.demo = Some(crate::agents::demo::repo());
    let roots = shell.share_roots().unwrap();
    _ = std::fs::remove_dir_all(roots.home.parent().unwrap());
    std::fs::create_dir_all(&roots.home).unwrap();
    std::fs::write(&roots.claude, r#"{"mcpServers": {"linear": {"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "Bearer ${LINEAR_TOKEN}"}}}}"#).unwrap();
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:1:Library");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:connectors");
    settle(&mut ui, &mut shell);
    settle(&mut ui, &mut shell);
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
    let files = || std::fs::read_dir(&roots.home).unwrap().count();
    assert!(node(&ui, "mcp:linear").is_some_and(|l| !l.contains("CLIs")) && node(&ui, "mcp-share:linear").is_none() && files() == 1 && !roots.state.exists(), "off: the card is as before and nothing is written");
    shell.config.share = true;
    settle(&mut ui, &mut shell);
    let chip = node(&ui, "mcp-share:linear").expect("on: a user server gets the chip");
    assert!(chip.starts_with("Share linear") && chip.contains("Codex: missing") && chip.contains("Antigravity: skipped"), "{chip}");
    assert!(node(&ui, "mcp:linear").is_some_and(|l| l.contains("in 0 of 2 CLIs")) && node(&ui, "mcp-share:context7").is_none(), "only servers in the user config");
    click(&mut ui, &mut shell, "mcp-share:linear");
    settle(&mut ui, &mut shell);
    let codex = roots.home.join(".codex").join("config.toml");
    assert!(std::fs::read_to_string(&codex).unwrap().contains("bearer_token_env_var = \"LINEAR_TOKEN\""));
    assert!(shell.notice.as_deref().is_some_and(|n| n.starts_with("Shared linear with Codex") && n.contains("Antigravity skipped")), "{:?}", shell.notice);
    assert!(node(&ui, "mcp-share:linear").is_some_and(|l| l.starts_with("Take back")) && node(&ui, "mcp:linear").is_some_and(|l| l.contains("in 1 of 2 CLIs")));
    click(&mut ui, &mut shell, "mcp-share:linear");
    settle(&mut ui, &mut shell);
    assert!(!std::fs::read_to_string(&codex).unwrap().contains("linear"), "taken back");
    shell.config.share = false;
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "mcp-share:linear").is_none());
    _ = std::fs::remove_dir_all(roots.home.parent().unwrap());
}

#[test]
fn setup_opens_from_the_more_menu_or_by_itself_and_the_demo_runs_nothing() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    assert!(shell.panels.is_empty(), "nothing opens before the first check");
    shell.toggle_settings(&mut ui);
    *lock(&shell.setup) = crate::setup::demo("missing").unwrap();
    settle(&mut ui, &mut shell);
    assert!(shell.top().settings, "a card the user opened keeps the focus");
    shell.toggle_settings(&mut ui);
    settle(&mut ui, &mut shell);
    assert!(shell.top().setup && shell.prompt_open(), "it opens once the other card is closed");
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
    assert!(node(&ui, "setup-step:0:current").is_some() && node(&ui, "setup-step:1:waiting").is_some());
    click(&mut ui, &mut shell, "setup-install-button");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
    assert!(lock(&shell.setup).job.is_none(), "the demo never runs the installer");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    *lock(&shell.setup) = crate::setup::demo("done").unwrap();
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "menu:2:Manage").is_some_and(|l| l.contains("Claude CLI 2.1.330 · update available")), "{:?}", node(&ui, "menu:2:Manage"));
    click(&mut ui, &mut shell, "menu:2:Manage");
    settle(&mut ui, &mut shell);
    assert!(shell.top().setup && ui.access.iter().any(|a| a.key == "group-tab:setup" && a.value.as_deref() == Some("selected")), "it was the tab shown last");
    assert!(shell.top().setup && node(&ui, "setup-step:2:done").is_some());
    assert!(node(&ui, "setup-newest-button").is_some_and(|l| l == "Update: Version 2.1.340 is out"));
    assert!(node(&ui, "setup-plan").is_some_and(|l| l.starts_with("Claude plan")));
    shell.notice = None;
    click(&mut ui, &mut shell, "setup-plan-button");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"), "the demo opens no page");
    assert!(!ui.access.iter().any(|a| a.key.starts_with("setup-provider:")), "a provider that is off has no row");
    shell.config.providers = vec!["codex".into(), "kiro".into()];
    shell.clis = (f32::MAX, std::array::from_fn(|k| PROVIDERS[k].id != "kiro"));
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, installed"));
    assert_eq!(node(&ui, "setup-provider:kiro-button").as_deref(), Some("Download: Kiro"));
    click(&mut ui, &mut shell, "setup-provider:codex-button");
    assert_eq!(shell.notice.take().as_deref(), Some("The demo changes nothing"));
    let demo = shell.repos.demo.take();
    assert!(matches!(click(&mut ui, &mut shell, "setup-provider:codex-button"), Some(Action::SignIn("codex", None))));
    assert!(matches!(click(&mut ui, &mut shell, "setup-provider:kiro-button"), Some(Action::Provider("kiro"))));
    *shell.signed.1.lock().unwrap() = std::array::from_fn(|k| PROVIDERS[k].id == "codex");
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "setup-provider:codex").is_some_and(|l| l == "Codex, signed in") && node(&ui, "setup-provider:codex-button").is_none());
    shell.versions.1.lock().unwrap()[0] = (Some("0.172.0".into()), Some("0.177.4".into()));
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, signed in · 0.172.0 · 0.177.4 is out"));
    assert_eq!(node(&ui, "setup-provider:codex-button").as_deref(), Some("Update: Codex"));
    let jobs = shell.cli_jobs.clone();
    let running = |phase: crate::setup::Phase| lock(&jobs).insert("codex", crate::setup::Cli { phase, lines: vec!["added 1 package".into()] });
    running(crate::setup::Phase::Running);
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "setup-provider:codex").is_some_and(|l| l == "Codex, Updating…") && node(&ui, "setup-version").is_some() && node(&ui, "setup-doing").is_none(), "a provider's update shows on its own row, not as Claude Code's");
    assert!(node(&ui, "setup-out:0").is_some(), "its own output shows under its row");
    running(crate::setup::Phase::Failed("Still 0.172.0 after the update; close its running chats and try again".into()));
    settle(&mut ui, &mut shell);
    assert!(node(&ui, "setup-failed:codex").is_some_and(|l| l.contains("Still 0.172.0")) && node(&ui, "setup-provider:codex-button").is_some(), "a failure stays on its row with the button to try again");
    running(crate::setup::Phase::Waiting);
    settle(&mut ui, &mut shell);
    assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, Waiting for another update…"));
    lock(&jobs).clear();
    settle(&mut ui, &mut shell);
    shell.repos.demo = demo;
    click(&mut ui, &mut shell, "setup-provider:codex-button");
    assert_eq!(shell.notice.take().as_deref(), Some("The demo changes nothing"), "the demo never runs a provider's updater");
    assert!(node(&ui, "setup-step:1:done").is_some_and(|l| l.contains("you@example.com")));
    *lock(&shell.setup) = crate::setup::demo("signing-in").unwrap();
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "setup-code-button");
    assert_eq!(shell.top().adding, Some(0), "Paste opens the code field");
    frame(&mut ui, &mut shell, vec![Key::Text("abc".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.top().adding.is_none() && lock(&shell.setup).code.is_none(), "the demo sends no code");
}

#[test]
fn the_memory_card_opens_from_the_more_menu_and_creates_edits_and_deletes_memory_files() {
    let home = std::env::temp_dir().join(format!("nova-memory-home-{}", std::process::id()));
    let base = std::env::temp_dir().join(format!("nova-memory-card-{}", std::process::id()));
    let project = base.join("api");
    _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&base));
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("CLAUDE.md"), "# Me\n").unwrap();
    let mut ui = Ui::new();
    let mut config = Config::default();
    config.folder = Some(project.clone());
    let mut shell = Shell::new(&mut ui, config);
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let by = |ui: &Ui, label: &str| ui.access.iter().find(|a| a.label == label).map(|a| a.key.clone()).unwrap_or_else(|| panic!("{label} is not on screen"));
    let loaded = |ui: &mut Ui, shell: &mut Shell| {
        for _ in 0..200 {
            if shell.top().file.as_ref().is_some_and(|f| matches!(f.body, editor::Body::Text { .. })) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
            frame(ui, shell, Vec::new());
        }
    };
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:3:Code");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:memory");
    settle(&mut ui, &mut shell);
    shell.panels.last_mut().unwrap().grow.y = 500.0;
    settle(&mut ui, &mut shell);
    assert!(shell.top().memory && ui.access.iter().any(|a| a.key == "memory-place" && a.label == "Project: api, the bar's folder"));
    assert!(ui.access.iter().any(|a| a.label == "Local: CLAUDE.local.md, not created"));
    assert!(!ui.access.iter().any(|a| a.label == "Delete CLAUDE.md"), "CLAUDE.md files are never deleted from the card");
    let user = by(&ui, "User: CLAUDE.md");
    click(&mut ui, &mut shell, &user);
    loaded(&mut ui, &mut shell);
    assert_eq!(shell.top().file.as_ref().map(|f| f.path.clone()), Some(home.join("CLAUDE.md")), "a click opens the file beside the list");
    settle(&mut ui, &mut shell);
    let view = |ui: &Ui| ui.access.iter().find(|a| a.key == "file-text").map(|a| a.label.clone()).unwrap_or_default();
    assert!(view(&ui).ends_with("preview"), "a Markdown file opens rendered: {}", view(&ui));
    click(&mut ui, &mut shell, "file-view:source");
    settle(&mut ui, &mut shell);
    assert!(view(&ui).contains("line"), "the Source tab shows the text to edit: {}", view(&ui));
    let create = by(&ui, "Create CLAUDE.md in Project");
    click(&mut ui, &mut shell, &create);
    assert!(project.join("CLAUDE.md").is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == project.join("CLAUDE.md")));
    loaded(&mut ui, &mut shell);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "file-text");
    frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+S".into())]);
    assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x");
    assert_eq!(shell.notice.as_deref(), Some("Saved CLAUDE.md"));
    let new = by(&ui, "New file in Project rules");
    click(&mut ui, &mut shell, &new);
    assert!(shell.top().adding.is_some());
    frame(&mut ui, &mut shell, vec![Key::Text("a/b".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(!shell.notice_ok && !project.join(".claude").exists(), "a name with a slash is refused");
    let input = shell.top().input;
    ui.set_input(input, "testing");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    let rule = project.join(".claude").join("rules").join("testing.md");
    assert_eq!(std::fs::read_to_string(&rule).unwrap(), "# testing\n");
    settle(&mut ui, &mut shell);
    let delete = by(&ui, "Delete testing.md");
    click(&mut ui, &mut shell, &delete);
    assert!(rule.is_file(), "the first click asks again");
    click(&mut ui, &mut shell, &delete);
    assert!(!rule.exists() && shell.top().file.is_none());
    assert_eq!(shell.notice.as_deref(), Some("Moved testing.md to the Recycle Bin"));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    shell.open_prompt(&mut ui, "/memory");
    let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(action, Some(Action::Slash(None, name, _)) if name == "memory"));
    shell.open_memory(&mut ui, Some(project.clone()), true, true);
    shell.panels.last_mut().unwrap().grow.y = 500.0;
    settle(&mut ui, &mut shell);
    assert!(shell.top().memory && shell.top().file.as_ref().is_some_and(|f| f.path == project.join("CLAUDE.md")), "/memory opens the card with the folder's CLAUDE.md");
    assert!(ui.access.iter().any(|a| a.label == "Project: api, the open chat's folder"));
    assert!(!shell.config.unified_instructions && !ui.access.iter().any(|a| a.label.contains("NOVA.md")), "the switch is off by default: no NOVA.md and no Adopt");
    assert!(!shell.nova_line(&project, "Use tabs") && !home.join("nova").exists() && !project.join("NOVA.md").exists(), "off writes nothing, and # still goes to CLAUDE.md");
    shell.config.unified_instructions = true;
    shell.open_memory(&mut ui, Some(project.clone()), false, false);
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.label == "User: NOVA.md, not created"), "each level shows NOVA.md first");
    let adopt = by(&ui, "Adopt NOVA.md in Project");
    click(&mut ui, &mut shell, &adopt);
    settle(&mut ui, &mut shell);
    assert_eq!(std::fs::read_to_string(project.join("NOVA.md")).unwrap(), "x");
    assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x", "adopting leaves the file as it was");
    assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "and opens NOVA.md");
    let made = by(&ui, "Project: CLAUDE.md, from NOVA.md");
    click(&mut ui, &mut shell, &made);
    assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "a generated file opens NOVA.md");
    std::fs::write(project.join("CLAUDE.md"), "mine").unwrap();
    shell.open_memory(&mut ui, Some(project.clone()), false, false);
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.label == "Project: CLAUDE.md, changed outside Nova"));
    let over = by(&ui, "Overwrite CLAUDE.md in Project");
    click(&mut ui, &mut shell, &over);
    assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x");
    assert!(shell.nova_line(&project, "Use tabs"), "# adds to NOVA.md when the folder has one");
    assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x\n- Use tabs\n");
    shell.open_memory(&mut ui, Some(project.clone()), true, true);
    shell.panels.last_mut().unwrap().grow.y = 500.0;
    settle(&mut ui, &mut shell);
    assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "/memory opens NOVA.md, not a file Nova writes");
    let delete = by(&ui, "Delete NOVA.md");
    click(&mut ui, &mut shell, &delete);
    click(&mut ui, &mut shell, &delete);
    assert!(!project.join("NOVA.md").exists() && project.join("CLAUDE.md").is_file(), "deleting NOVA.md leaves the files it wrote");
    _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&base));
}

#[test]
fn the_projects_card_opens_a_project_with_its_defaults_and_chats_and_forgets_one_without_touching_its_folder() {
    let api = std::env::temp_dir().join(format!("nova-projects-card-{}", std::process::id())).join("api");
    let made = crate::config::projects_dir(false).unwrap().join("Receipts");
    _ = (std::fs::remove_dir_all(&api), std::fs::remove_dir_all(&made));
    std::fs::create_dir_all(&api).unwrap();
    std::fs::write(api.join("notes.md"), "# Notes\n").unwrap();
    let mut ui = Ui::new();
    let project = crate::config::Project { name: "api".into(), folder: api.clone(), pinned: vec![api.join("notes.md")], model: "claude-opus-5-5".into(), mode: "plan".into(), ..Default::default() };
    let mut shell = Shell::new(&mut ui, Config { projects: vec![project], ..Config::default() });
    let mut store = Store::default();
    for (id, folder) in [("here", api.clone()), ("elsewhere", PathBuf::from("elsewhere"))] {
        store.apply(id, AgentEvent::Init { source: Source::External, folder, model: "claude-sonnet-5-5".into(), mode: "auto".into() });
        store.apply(id, AgentEvent::Title(format!("Chat {id}")));
    }
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:3:Code");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:projects");
    settle(&mut ui, &mut shell);
    settle(&mut ui, &mut shell);
    assert!(shell.top().projects && on(&ui, "project:0") && on(&ui, "project-new") && on(&ui, "project-add-add"));
    click(&mut ui, &mut shell, "project:0");
    settle(&mut ui, &mut shell);
    let c = &shell.config;
    assert_eq!((c.folder.as_ref(), c.model.as_str(), c.effort.as_str(), c.mode.as_str()), (Some(&api), "claude-opus-5-5", "high", "plan"), "opening a project sets the bar's folder and the defaults it has");
    assert!(on(&ui, "project-instructions-create"), "a folder with no CLAUDE.md offers to make one");
    click(&mut ui, &mut shell, "project-instructions-create");
    settle(&mut ui, &mut shell);
    assert!(api.join("CLAUDE.md").is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md") && f.focus), "the instructions tab edits the folder's CLAUDE.md, ready for typing");
    click(&mut ui, &mut shell, "project-tab:Pinned files");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-pin:0");
    (0..40).for_each(|_| {
        settle(&mut ui, &mut shell);
        std::thread::sleep(std::time::Duration::from_millis(5));
    });
    assert!(shell.top().file.as_ref().is_some_and(|f| f.path == api.join("notes.md")) && ui.access.iter().any(|a| a.key == "file-text" && a.label.ends_with("preview")), "a pinned file opens in the card as its preview");
    click(&mut ui, &mut shell, "file-view:source");
    let top = shell.panels.last_mut().unwrap();
    let file = top.file.as_mut().unwrap();
    file.focus = true;
    frame(&mut ui, &mut shell, vec![Key::Text("Hi ".into())]);
    assert!(shell.top().file.as_ref().is_some_and(|f| f.edited), "and takes typing");
    let save = shell.config.key("save").to_string();
    frame(&mut ui, &mut shell, vec![Key::Shortcut(save)]);
    assert!(std::fs::read_to_string(api.join("notes.md")).unwrap().contains("Hi "), "the save key writes it");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    assert!(shell.top().file.is_none() && shell.top().folder.is_some() && on(&ui, "project-pin:0"), "Esc closes the file and keeps the list");
    click(&mut ui, &mut shell, "project-pin:0");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(shell.top().file.is_none() && shell.top().folder.is_some(), "also while it shows the preview");
    click(&mut ui, &mut shell, "project-pin:0");
    click(&mut ui, &mut shell, "project-tab:Instructions");
    settle(&mut ui, &mut shell);
    assert!(shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md")), "the instructions tab goes back to CLAUDE.md");
    click(&mut ui, &mut shell, "project-tab:Pinned files");
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "project-pin:0") && matches!(click(&mut ui, &mut shell, "project-pin-add-pin"), Some(Action::PinFile(f)) if f == api));
    click(&mut ui, &mut shell, "project-tab:Memory");
    settle(&mut ui, &mut shell);
    let files = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("memory-file:")).count();
    assert!(ui.access.iter().any(|a| a.key == "memory-place" && a.label.starts_with("Project: api")) && files(&ui) > 2 && ui.access.iter().any(|a| a.key.starts_with("memory-new:")), "the tab lists the project's memory files itself, with New file");
    assert!(shell.top().projects && shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md")), "and edits them beside the list, in the Projects card");
    shell.panels.last_mut().and_then(|p| p.file.as_mut()).unwrap().focus = true;
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    assert!(shell.top().file.is_none() && shell.top().folder.is_some(), "Esc closes the file being edited before it leaves the project");
    click(&mut ui, &mut shell, "project-tab:Settings");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-default:1");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:2:Medium");
    assert_eq!(shell.config.projects[0].effort, "medium");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-default:1");
    settle(&mut ui, &mut shell);
    let (row, option) = (ui.access.iter().find(|a| a.key == "project-default:2").map(|a| a.rect).unwrap(), ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| a.rect).unwrap());
    assert!(option.overlaps(&row), "the first option lies over the next row");
    click(&mut ui, &mut shell, "menu:0:Bar's choice");
    settle(&mut ui, &mut shell);
    assert_eq!(shell.config.projects[0].effort, "", "the option is picked");
    assert!(shell.top().menu.as_ref().is_none_or(|m| m.0 != 2), "and the row under it does not open its menu");
    assert!(matches!(click(&mut ui, &mut shell, "project-folder-add-add"), Some(Action::ProjectFolder(f)) if f == api));
    shell.add_project_folder(&api, "web".into());
    shell.add_project_folder(&api, "web".into());
    assert_eq!(shell.config.projects[0].folders, [PathBuf::from("web")], "a folder is in the project once");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-folder:0-remove");
    assert!(shell.config.projects[0].folders.is_empty());
    click(&mut ui, &mut shell, "project-tab:Threads");
    settle(&mut ui, &mut shell);
    assert!(matches!(click(&mut ui, &mut shell, "project-coordinator-start"), Some(Action::Coordinate(f)) if f == api));
    shell.panels.last_mut().unwrap().closing = false;
    shell.config.projects[0].coordinator = "lead".into();
    shell.config.projects[0].add_thread("gone", "Write the docs");
    shell.config.projects[0].add_thread("done", "Old job");
    shell.config.thread("done").unwrap().resolved = true;
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "project-thread:gone") && on(&ui, "project-group:Idle") && on(&ui, "project-group:Resolved") && !on(&ui, "project-group:Working"), "a thread Nova has not loaded is idle, under its saved title");
    assert!(on(&ui, "project-tasks-none"), "an empty list says what goes there");
    for (name, after, thread) in [("Docs", vec![], "gone"), ("Release ".repeat(40).trim(), vec![1], "")] {
        crate::team::edit(shell.team.list(&api), &serde_json::json!({"action": "add", "name": name, "after": after, "thread": thread}), &shell.config.projects[0].threads).unwrap();
    }
    settle(&mut ui, &mut shell);
    let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
    assert_eq!((said(&ui, "project-tasks"), said(&ui, "project-task:1")), ("Tasks (2 open)".into(), "#1 Docs, In progress".into()));
    assert!(said(&ui, "project-task:2").ends_with("Waits for #1") && !on(&ui, "project-tasks-none"));
    assert!(matches!(click(&mut ui, &mut shell, "project-task:1"), Some(Action::Open(id)) if id == "gone"));
    shell.panels.last_mut().unwrap().closing = false;
    for _ in 0..5 {
        crate::team::edit(shell.team.list(&api), &serde_json::json!({"action": "add", "name": "Old", "done": true}), &[]).unwrap();
    }
    settle(&mut ui, &mut shell);
    assert!(said(&ui, "project-tasks-older") == "2 more done" && on(&ui, "project-task:7") && !on(&ui, "project-task:3"), "only the last finished tasks take room");
    shell.team.list(&api).retain(|t| !t.done);
    settle(&mut ui, &mut shell);
    assert!(matches!(click(&mut ui, &mut shell, "project-thread:gone-resolve"), Some(Action::Resolve(id, true)) if id == "gone"));
    assert!(matches!(click(&mut ui, &mut shell, "project-thread:done-reopen"), Some(Action::Resolve(id, false)) if id == "done"));
    assert!(matches!(click(&mut ui, &mut shell, "project-coordinator-pause"), Some(Action::Pause(f)) if f == api));
    shell.config.projects[0].paused = true;
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "project-coordinator-resume") && ui.access.iter().any(|a| a.key == "project-coordinator" && a.label == "Coordinator, Paused"));
    assert!(on(&ui, "project-chat:here") && !on(&ui, "project-chat:elsewhere"), "only the chats in the project's folder");
    let r = ui.access.iter().find(|a| a.key == "project-chat:here").map(|a| a.rect).unwrap();
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    ui.input.pressed = false;
    assert_eq!(shell.showing(), Some("here"), "a past chat opens like it does from the session list");
    shell.toggle_projects(&mut ui);
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project:0-remove");
    settle(&mut ui, &mut shell);
    assert!(shell.config.projects.len() == 1 && ui.access.iter().any(|a| a.key == "project:0" && a.label.starts_with("Remove api?")), "the first click only asks");
    click(&mut ui, &mut shell, "project:0-keep");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "project:0" && a.label.starts_with("api")) && !on(&ui, "project:0-keep"), "Keep puts the row back");
    click(&mut ui, &mut shell, "project:0-remove");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project:0-remove");
    assert!(shell.config.projects.is_empty() && api.join("notes.md").is_file() && api.join("CLAUDE.md").is_file(), "removing forgets the project and leaves its folder");
    shell.take_back(&mut ui);
    assert_eq!(shell.config.projects.len(), 1, "Undo puts it back");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "project-new-new");
    frame(&mut ui, &mut shell, vec![Key::Text("a/b".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(!shell.notice_ok && shell.config.projects.len() == 1, "a name with a slash is refused");
    let input = shell.top().input;
    ui.set_input(input, "Receipts");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(made.is_dir() && shell.config.projects.last().is_some_and(|p| p.folder == made && p.name == "Receipts"), "a new project makes its folder");
    let elsewhere = api.parent().unwrap().join("elsewhere");
    shell.config.projects_parent = Some(elsewhere.clone());
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "project-new" && a.label == format!("New project, in {}", elsewhere.display())));
    assert!(matches!(click(&mut ui, &mut shell, "project-new-folder"), Some(Action::ProjectParent)));
    click(&mut ui, &mut shell, "project-new-new");
    ui.set_input(input, "Trips");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.config.projects.last().is_some_and(|p| p.folder == elsewhere.join("Trips") && p.folder.is_dir()), "a new project lands in the parent folder that was picked");
    _ = (std::fs::remove_dir_all(api.parent().unwrap()), std::fs::remove_dir_all(&made));
}

#[test]
fn the_more_menu_opens_release_notes_and_feedback_and_the_commands_open_doctor_and_sign_out() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:6:Release notes");
    settle(&mut ui, &mut shell);
    assert!(shell.top().notes);
    assert!(ui.access.iter().any(|a| a.key == "notes-section:0:0" && a.label.starts_with(env!("CARGO_PKG_VERSION")) && a.label.ends_with("· running")), "Nova's newest entry comes first and is marked");
    click(&mut ui, &mut shell, "notes-tab:Claude Code");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "notes-section:1:0" && a.label == "2.1.340"));
    assert!(ui.access.iter().any(|a| a.key == "notes-section:1:2" && a.label == "2.1.337 · installed"), "the demo's installed CLI is marked");
    let nav = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("notes-nav:")).map(|a| (a.label.clone(), a.value.is_some())).collect::<Vec<_>>();
    assert_eq!(nav(&ui), [("2.1.340".into(), true), ("2.1.339".into(), false), ("2.1.337 · installed".into(), false)]);
    for i in [2, 1] {
        click(&mut ui, &mut shell, &format!("notes-nav:{i}"));
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(nav(&ui)[i].1, "the version clicked is the one marked");
        let at = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.y);
        assert!(at(&format!("notes-section:1:{i}")).is_some() && at(&format!("notes-section:1:{}", i - 1)).is_none(), "and it starts the page, the last one too");
    }
    frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("VERTEX".into())]);
    settle(&mut ui, &mut shell);
    assert_eq!(nav(&ui), [("2.1.337 · installed".into(), true)], "the search keeps the versions that say it, in any case");
    frame(&mut ui, &mut shell, vec![Key::Text("zzz".into())]);
    settle(&mut ui, &mut shell);
    assert!(nav(&ui).is_empty() && ui.access.iter().any(|a| a.key == "notes-none"));
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    settle(&mut ui, &mut shell);
    assert!(nav(&ui).len() == 3 && !shell.top().closing && ui.find.is_empty(), "Escape clears the search first");
    shell.demo_notes(&mut ui, "offline");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "notes-offline") && ui.access.iter().any(|a| a.key == "notes-retry"));
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key == "menu:8:Send feedback") && ui.access.iter().any(|a| a.key == "menu:10:About Nova"), "the whole menu fits without scrolling");
    assert!(matches!(click(&mut ui, &mut shell, "menu:7:Check for updates"), Some(Action::Tray(TrayEvent::Update))));
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:8:Send feedback");
    assert_eq!(shell.notice.as_deref(), Some("The demo opens no browser"));
    shell.feedback(&mut ui, "Paste & crash");
    let url = ui.link.take().unwrap_or_default();
    assert!(url.starts_with("https://github.com/joezhuo2/nova/issues/new?body=") && url.ends_with("&title=Paste%20%26%20crash"), "{url}");
    assert!(!url.contains("Users") && !url.contains("%5C"), "no paths go into the link: {url}");
    for name in ["doctor", "logout", "release-notes", "feedback", "bug", "issue"] {
        shell.open_prompt(&mut ui, &format!("/{name}"));
        let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Slash(None, ref n, _)) if n == name), "/{name} is Nova's own");
    }
    ui.link = None;
    shell.adapter = "Radeon (Dx12, IntegratedGpu)".into();
    (shell.config.providers, shell.config.mode) = (vec!["codex".into()], "secret mode of acme".into());
    shell.config.remotes = crate::agents::demo::remotes();
    shell.report(&mut ui, "Paste & crash");
    settle(&mut ui, &mut shell);
    let text = shell.top().report.as_ref().map(|r| r.text.clone()).unwrap();
    assert!(text.contains(env!("CARGO_PKG_VERSION")) && text.contains("Radeon") && text.contains("Providers: codex") && !text.contains("acme"), "{text}");
    assert!(shell.config.remotes.iter().all(|h| text.lines().filter(|l| !l.starts_with("- OS: ")).all(|l| !l.contains(&h.name) && !l.contains(h.remote.target()))), "a remote is counted, not named");
    assert!(ui.access.iter().any(|a| a.key == "report-text" && a.label == text) && ui.link.is_none(), "the whole text shows before anything opens");
    click(&mut ui, &mut shell, "report-open");
    let url = ui.link.take().unwrap_or_default();
    assert!(url.starts_with("https://github.com/joezhuo2/nova/issues/new?body=") && url.ends_with("&title=Paste%20%26%20crash") && url.len() < 2000, "{url}");
    assert!(!url.contains("Settings%0A") && url.contains("What%20happened"));
    shell.more_run(&mut ui, "about", None);
    settle(&mut ui, &mut shell);
    assert!(shell.top().about && ui.access.iter().any(|a| a.key == "about-version" && a.label.starts_with(env!("CARGO_PKG_VERSION"))));
    for (key, end) in [("about-source", "/nova"), ("about-releases", "/nova/releases"), ("about-privacy", "/docs/privacy.md"), ("about-licence", "/LICENSE")] {
        click(&mut ui, &mut shell, key);
        assert!(ui.link.take().is_some_and(|l| l.starts_with("https://github.com/joezhuo2/nova") && l.ends_with(end)), "{key}");
    }
    shell.more_run(&mut ui, "about", None);
    assert!(shell.top().closing, "the row closes the card again");
    shell.open_doctor(&mut ui, None);
    settle(&mut ui, &mut shell);
    assert!(shell.top().doctor && ui.access.iter().any(|a| a.key == "doctor-again"));
    assert!(ui.access.iter().any(|a| a.key.starts_with("doctor-check:") && a.key.ends_with(":fail") && a.label.starts_with("Project settings")));
    *lock(&shell.setup) = crate::setup::demo("done").unwrap();
    shell.sign_out(&mut ui);
    settle(&mut ui, &mut shell);
    assert!(shell.top().setup && ui.access.iter().any(|a| a.key == "setup-sign-out-button"), "/logout asks once more in the Setup card");
    click(&mut ui, &mut shell, "setup-sign-out-button");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
    settle(&mut ui, &mut shell);
    assert!(!ui.access.iter().any(|a| a.key == "setup-sign-out-button"), "the question goes once answered");
}

#[test]
fn the_cloud_card_picks_whose_cloud_runs_the_prompt() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { providers: vec!["kiro".into()], ..Config::default() });
    let store = Store::default();
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
    ui.set_input(shell.top().input, "fix the build");
    let tap = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key) || a.label.starts_with(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen: {:?}", ui.access.iter().map(|a| &a.key).collect::<Vec<_>>()));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, false);
        ui.input.pressed = false;
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, false)));
        action
    };
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
    tap(&mut ui, &mut shell, "cloud-host");
    tap(&mut ui, &mut shell, "menu:1:Kiro");
    assert_eq!(shell.top().picked_cloud, 1);
    assert!(matches!(tap(&mut ui, &mut shell, "cloud-send"), Some(Action::Slash(None, _, text)) if text == "kiro: fix the build"));
}

#[test]
fn alt_k_starts_a_cloud_prompt_and_a_cloud_session_teleports_from_alt_t_or_its_menu() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("session_01A", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: String::new(), mode: String::new() });
    store.apply("session_01A", AgentEvent::Cloud(Some("https://claude.ai/code/session_01A".into())));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
    assert!(shell.top().cloud, "the Cloud session tab opens");
    ui.set_input(shell.top().input, "fix the build");
    assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, false), Some(Action::Slash(None, name, text)) if name == "cloud" && text == "fix the build"));
    assert!(shell.top().closing, "sending closes the card");
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
    ui.set_input(shell.top().input, "half a tho");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, false);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
    assert_eq!(ui.inputs[shell.top().input].text(), "half a tho", "unsent text comes back");
    shell.open_prompt(&mut ui, "typed first");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
    assert!(shell.top().fresh() && ui.inputs[shell.top().input].text() == "/cloud typed first", "a prompt with text in it becomes the cloud prompt in place");
    shell.open_aimed(&mut ui, "session_01A".into());
    assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+T".into())], &store, false), Some(Action::Teleport(id)) if id == "session_01A"));
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, false);
        ui.input.pressed = false;
        (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, false)).fold(action, Option::or)
    };
    press(&mut ui, &mut shell, "card-more");
    assert!(matches!(press(&mut ui, &mut shell, "Teleport"), Some(Action::Teleport(id)) if id == "session_01A"));
}

#[test]
fn claude_card_edits_the_project_settings_file_and_keeps_other_keys() {
    let dir = std::env::temp_dir().join(format!("nova-claude-card-{}", std::process::id()));
    let file = dir.join(".claude").join("settings.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"hooks": {}, "permissions": {"allow": ["Bash(ls)"]}, "env": {"FOO": "1"}}"#).unwrap();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_claude(&mut ui, Some(dir.clone()), true);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let press = |ui: &mut Ui, shell: &mut Shell, label: &str| {
        let r = ui.access.iter().find(|n| n.label == label).map(|n| n.rect).unwrap_or_else(|| panic!("{label} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame(ui, shell, Vec::new());
        (ui.input.cursor, ui.input.pressed) = (None, false);
    };
    let page = |ui: &mut Ui, shell: &mut Shell, name: &str| {
        click(ui, shell, &format!("claude-page:{name}"));
        (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    };
    assert!(ui.access.iter().any(|n| n.label == "Permission mode") && !ui.access.iter().any(|n| n.label == "Remove Allow Bash(ls)"), "it opens on General");
    page(&mut ui, &mut shell, "Permissions");
    assert!(ui.access.iter().any(|n| n.label == "Remove Allow Bash(ls)"), "the project file's rules are listed");
    press(&mut ui, &mut shell, "Add a deny rule");
    frame(&mut ui, &mut shell, vec![Key::Text("Read(./.env)".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    page(&mut ui, &mut shell, "General");
    press(&mut ui, &mut shell, "Permission mode");
    let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(read()["permissions"]["defaultMode"].is_null() && shell.top().menu.is_some(), "a choice opens a menu instead of stepping on");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(shell.top().menu.is_none(), "the menu closes once a choice is made");
    page(&mut ui, &mut shell, "Environment");
    press(&mut ui, &mut shell, "Remove variable FOO=1");
    assert_eq!(read()["env"]["FOO"], "1", "the first click on a variable only asks");
    press(&mut ui, &mut shell, "Remove variable FOO=1");
    let saved = read();
    assert_eq!(saved, serde_json::json!({"hooks": {}, "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(./.env)"], "defaultMode": "auto"}}));
    page(&mut ui, &mut shell, "General");
    press(&mut ui, &mut shell, "Sandbox for commands");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    shell.panels.last_mut().unwrap().scroll.target = 9999.0;
    (0..150).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(!ui.access.iter().any(|n| n.label.contains("MCP")), "MCP servers moved to the Connectors card");
    assert!(!ui.access.iter().any(|n| n.label == "Add a hook" || n.label == "Install a plugin" || n.label == "Hooks" || n.label == "Plugins"), "hooks and plugins moved to the Skills and plugins card");
    page(&mut ui, &mut shell, "Subagents");
    press(&mut ui, &mut shell, "Add a subagent");
    frame(&mut ui, &mut shell, vec![Key::Text("reviewer: reviews a diff".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    (0..3).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let fields = ui.access.iter().any(|n| n.label == "Model of reviewer");
    let (saved, made) = (read(), std::fs::read_to_string(dir.join(".claude").join("agents").join("reviewer.md")));
    _ = std::fs::remove_dir_all(&dir);
    assert_eq!(saved["sandbox"], serde_json::json!({"enabled": true}), "a switch is saved as a JSON boolean");
    assert!(made.is_ok_and(|text| text.contains("description: reviews a diff")) && fields, "a new subagent is written and opens for editing");
}

#[test]
fn skills_and_plugins_opens_from_the_more_menu_creates_and_deletes_a_skill_lists_plugins_and_edits_hooks() {
    let home = std::env::temp_dir().join(format!("nova-skills-home-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("skills").join("old")).unwrap();
    std::fs::create_dir_all(home.join("plugins")).unwrap();
    std::fs::write(home.join("skills").join("old").join("SKILL.md"), "---\nname: old\ndescription: An old skill\n---\n").unwrap();
    std::fs::write(home.join("plugins").join("installed_plugins.json"), r#"{"version": 2, "plugins": {"abc@m": [{"scope": "user", "installPath": "C:\\nowhere"}], "hello@m": [{"scope": "user", "installPath": "C:\\nowhere"}]}}"#).unwrap();
    std::fs::write(home.join("settings.json"), r#"{"enabledPlugins": {"hello@m": true}}"#).unwrap();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:1:Library");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:skills");
    settle(&mut ui, &mut shell);
    settle(&mut ui, &mut shell);
    assert!(shell.top().skills && on(&ui, "skill:user:old"), "the menu item opens the card with the user's skills");
    click(&mut ui, &mut shell, "skill-create");
    frame(&mut ui, &mut shell, vec![Key::Text("notes: Takes notes".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    let made = home.join("skills").join("notes").join("SKILL.md");
    assert!(made.is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == made), "a new skill is written and opens to edit");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "file-close");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "skill-delete:notes");
    assert!(made.is_file(), "the first click only asks");
    click(&mut ui, &mut shell, "skill-delete:notes");
    assert!(!home.join("skills").join("notes").exists() && home.join("skills").join("old").exists());
    click(&mut ui, &mut shell, "skills-section:Browse");
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "browse-head:Most installed on skills.sh") && on(&ui, "browse-install:skill:anthropics/skills/pdf") && on(&ui, "browse:skill:vercel-labs/skills/find-skills"), "Browse opens on the most installed public skills");
    click(&mut ui, &mut shell, "skill-search");
    frame(&mut ui, &mut shell, vec![Key::Text("docx".into())]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "library-online:skills");
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "browse-head:Skills on skills.sh") && on(&ui, "browse-install:skill:anthropics/skills/docx") && !on(&ui, "browse:skill:anthropics/skills/pdf"), "a search lists only what matches");
    std::fs::create_dir_all(home.join("skills").join("docx")).unwrap();
    ui.time += 3.0;
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "browse:skill:anthropics/skills/docx") && !on(&ui, "browse-install:skill:anthropics/skills/docx"), "a skill you already have offers no Install");
    click(&mut ui, &mut shell, "group-tab:plugins");
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "plugin-update:hello@m") && on(&ui, "plugin-uninstall:hello@m") && on(&ui, "plugins-update-all"));
    let rows = |ui: &Ui| ui.access.iter().filter(|n| n.label.starts_with("Plugin ")).map(|n| (n.label.clone(), n.value.clone().unwrap_or_default())).collect::<Vec<_>>();
    let (off, lit) = (("Plugin abc@m".to_string(), "off".to_string()), ("Plugin hello@m".to_string(), "on".to_string()));
    assert_eq!(rows(&ui), [off.clone(), lit.clone()], "in the order they were added, each with a switch");
    click(&mut ui, &mut shell, "library-sort");
    click(&mut ui, &mut shell, "library-sort");
    settle(&mut ui, &mut shell);
    assert_eq!(rows(&ui), [lit, off], "the ones that are on come first");
    let r = ui.access.iter().find(|n| n.label == "Plugin abc@m").unwrap().rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
    frame(&mut ui, &mut shell, Vec::new());
    ui.input.pressed = false;
    frame(&mut ui, &mut shell, Vec::new());
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
    assert_eq!((&saved["enabledPlugins"]["abc@m"], rows(&ui)[0].0.as_str()), (&Value::Bool(true), "Plugin hello@m"), "a switched row waits under the pointer");
    ui.input.cursor = None;
    settle(&mut ui, &mut shell);
    assert_eq!(rows(&ui)[0].0, "Plugin abc@m", "then takes its place");
    click(&mut ui, &mut shell, "skills-section:Hooks");
    settle(&mut ui, &mut shell);
    let r = ui.access.iter().find(|n| n.label == "Add a hook").map(|n| n.rect).expect("the hooks editor is in this card");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    frame(&mut ui, &mut shell, Vec::new());
    ui.input.pressed = false;
    frame(&mut ui, &mut shell, vec![Key::Text("Stop = say done".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
    _ = std::fs::remove_dir_all(&home);
    assert_eq!(saved["hooks"], serde_json::json!({"Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]}));
    assert_eq!(saved["enabledPlugins"]["hello@m"], true, "other keys are kept");
}

#[test]
fn a_plugin_follows_the_scope_below_until_its_own_scope_sets_it() {
    let v = |on: Option<bool>| on.map_or(serde_json::json!({}), |on| serde_json::json!({"enabledPlugins": {"p": on}}));
    let on = |own, under: &[Option<bool>]| plugin_on(&v(own), &under.iter().map(|u| v(*u)).collect::<Vec<_>>(), "p");
    assert_eq!([on(None, &[]), on(None, &[Some(true)]), on(Some(false), &[Some(true)]), on(None, &[Some(true), Some(false)]), on(None, &[Some(true), None])], [false, true, false, false, true]);
}

#[test]
fn the_more_menu_opens_usage_history_with_its_chart_projects_and_range_switch() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.repos.demo = Some(crate::agents::demo::repo());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:2:Manage");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:history");
    settle(&mut ui, &mut shell);
    assert!(shell.top().history && shell.prompt_open());
    settle(&mut ui, &mut shell);
    let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
    assert!(label(&ui, "usage-chart").starts_with("Tokens per day, last 30 days: "));
    shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
    settle(&mut ui, &mut shell);
    assert!(label(&ui, "usage-provider:0").starts_with("Claude: ") && label(&ui, "usage-project:0").is_empty(), "the providers show first, without the projects");
    assert!(label(&ui, "usage-donut").starts_with("Share of sessions by provider: Claude "), "{}", label(&ui, "usage-donut"));
    shell.panels.last_mut().unwrap().scroll.target -= ui.px(150.0);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "usage-view:By project");
    assert!(label(&ui, "usage-donut").starts_with("Share of tokens by project: nova "), "{}", label(&ui, "usage-donut"));
    shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
    settle(&mut ui, &mut shell);
    assert!(label(&ui, "usage-project:0").starts_with("nova: ") && label(&ui, "usage-provider:0").is_empty(), "the busiest project comes first");
    click(&mut ui, &mut shell, "usage-sort:tokens");
    settle(&mut ui, &mut shell);
    assert!(!label(&ui, "usage-project:0").starts_with("nova: ") && label(&ui, "usage-sort:tokens").ends_with("fewest first"), "a click on the sorted header turns the order around");
    click(&mut ui, &mut shell, "usage-sort:sessions");
    settle(&mut ui, &mut shell);
    assert_eq!(label(&ui, "usage-sort:sessions"), "Sorted by sessions, most first");
    click(&mut ui, &mut shell, "usage-range:7 days");
    settle(&mut ui, &mut shell);
    assert!(label(&ui, "usage-chart").starts_with("Tokens per day, last 7 days"));
    click(&mut ui, &mut shell, "usage-insights");
    assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
}

#[test]
fn leaving_with_agents_running_asks_first_and_holds_everything_under_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    for i in 0..6 {
        let id = format!("a{i}");
        store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply(&id, AgentEvent::Title(format!("Task {i}")));
        store.apply(&id, AgentEvent::Status(Status::Working));
    }
    let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
    let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(ui, shell, Vec::new(), store, true)
    };

    shell.ask_leave(&mut ui, true);
    assert!(shell.wants_keys());
    settle(&mut ui, &mut shell, &store);
    assert!(label(&ui, "leave:title").unwrap().starts_with("Update Nova? Stops 6 agents"));
    assert_eq!(label(&ui, "leave:yes").as_deref(), Some("Update"));
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true).is_none(), "Enter alone stops no agent");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+K".into())], &store, true);
    assert!(label(&ui, "palette-search").is_none() && label(&ui, "leave:yes").is_some(), "hotkeys wait for the answer");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    settle(&mut ui, &mut shell, &store);
    assert!(label(&ui, "leave:title").is_none() && !shell.wants_keys(), "Escape keeps the agents");

    shell.ask_leave(&mut ui, false);
    settle(&mut ui, &mut shell, &store);
    assert!(matches!(press(&mut ui, &mut shell, &store, "leave:yes"), Some(Action::Leave(false))));
    settle(&mut ui, &mut shell, &store);

    shell.ask_leave(&mut ui, true);
    (0..6).for_each(|i| store.apply(&format!("a{i}"), AgentEvent::Status(Status::Waiting)));
    settle(&mut ui, &mut shell, &store);
    assert!(label(&ui, "leave:title").unwrap().contains("have finished"), "the card follows agents that finish");
}

#[test]
fn peek_shows_the_chat_of_a_strand_while_held_and_takes_no_clicks() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Title("Fix the parser".into()));
    (0..40).for_each(|n| store.apply("a", AgentEvent::Text(Message { text: format!("line {n}"), ..Default::default() })));
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    let card = |ui: &Ui| ui.access.iter().find(|a| a.key == "peek").map(|a| (a.label.clone(), a.rect));
    settle(&mut ui, &mut shell);
    shell.peek("a", Vec2::new(5000.0, 5000.0));
    settle(&mut ui, &mut shell);
    let (label, r) = card(&ui).unwrap();
    assert!(label.starts_with("Peek at Fix the parser") && !ui.access.iter().any(|a| a.key.starts_with("row:")));
    assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= ui.size.x && r.y + r.h <= ui.size.y, "{r:?}");
    shell.peek("b", Vec2::ZERO);
    assert_eq!(shell.peeking(), Some("a"), "a repeating key keeps the first strand");
    shell.unpeek();
    settle(&mut ui, &mut shell);
    assert!(card(&ui).is_none() && shell.peeking().is_none());
    shell.peek("a", Vec2::ZERO);
    shell.open_prompt(&mut ui, "");
    settle(&mut ui, &mut shell);
    assert!(card(&ui).is_none(), "a card that takes the keys ends it");
}

#[test]
fn the_palette_ranks_prefix_then_word_start_then_initials_then_inside_then_scattered() {
    assert_eq!(rank("Settings", "", "set"), Some(0));
    assert_eq!(rank("Usage history", "", "USAGE"), Some(0), "any case");
    assert_eq!(rank("Next model", "", "mod"), Some(1));
    assert_eq!(rank("Command palette", "", "cp"), Some(2));
    assert_eq!(rank("Background tasks", "", "ask"), Some(3));
    assert_eq!(rank("Session list", "", "ssnl"), Some(4));
    assert_eq!(rank("Connectors", "MCP servers", "mcp"), Some(5), "the description counts last");
    assert_eq!(rank("Connectors", "MCP servers", "xyz"), None);
}

#[test]
fn ctrl_k_opens_the_command_palette_which_finds_and_runs_actions_settings_hotkeys_and_sessions() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Title("Fix the parser".into()));
    store.apply("a", AgentEvent::Text(Message { text: "It drops the semicolon at the end".into(), ..Default::default() }));
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| {
        let action = frame_with(ui, shell, keys, &store, true);
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        action
    };
    let open = |ui: &mut Ui, shell: &mut Shell, typed: &str| {
        step(ui, shell, vec![Key::Shortcut("Ctrl+K".into())]);
        step(ui, shell, vec![Key::Text(typed.into())]);
    };
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    open(&mut ui, &mut shell, "");
    assert!(has(&ui, "palette-search") && has(&ui, "heading:More") && !has(&ui, "menu:0:More"), "an empty query lists the rows under headings, which take no selection");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(!has(&ui, "palette-search"), "Escape closes it");

    open(&mut ui, &mut shell, "tasks");
    let first = ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| (a.key.clone(), a.label.clone())).unwrap();
    assert!(first.0 == "menu:0:Background tasks" && first.1.ends_with(", Ctrl+J"), "{first:?}");
    assert!(!has(&ui, "heading:More"), "a query ranks the rows without headings");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.top().tasks && !has(&ui, "palette-search"), "Enter runs the More menu's own row and closes the palette");

    open(&mut ui, &mut shell, "next model");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.replay.as_deref(), Some("Alt+M"), "a hotkey row presses its hotkey");

    open(&mut ui, &mut shell, "reduce motion");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(shell.top().settings && ui.inputs[shell.search_input].text() == "Reduce motion" && shell.row == Some(HOTKEYS.len() + 1), "a setting opens Settings at its row");

    open(&mut ui, &mut shell, "parser");
    assert!(has(&ui, "menu:0:Fix the parser"));
    let r = ui.access.iter().find(|a| a.key == "menu:0:Fix the parser").map(|a| a.rect).unwrap();
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    step(&mut ui, &mut shell, Vec::new());
    ui.input.pressed = false;
    assert!(matches!(step(&mut ui, &mut shell, Vec::new()), None) && shell.fly.take().is_some_and(|f| f.0 == "a"), "a click on a session flies to its strand");
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

    open(&mut ui, &mut shell, "Semicolon");
    assert!(has(&ui, "heading:In messages") && has(&ui, "menu:1:Fix the parser"), "a word said in a chat finds the chat");
    let action = step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(action, Some(Action::Open(ref id)) if id == "a") && shell.fly.take().is_some_and(|f| f.0 == "a"));
    shell.open_aimed(&mut ui, "a".into());
    assert!(shell.top().finding && ui.inputs[shell.find_input].text() == "semicolon", "the chat opens at the words that were searched");
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

    open(&mut ui, &mut shell, "semi");
    let y = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.y);
    let (said, other) = (y(&ui, "heading:In messages"), y(&ui, "heading:Other matches"));
    assert!(said.is_some() && other > said, "looser matches come after the words themselves");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

    open(&mut ui, &mut shell, "");
    assert!(has(&ui, "heading:Recent") && has(&ui, "menu:1:Fix the parser"), "what ran last comes first");
    assert!(has(&ui, "heading:This chat"), "the open chat's own menu is offered");
}

#[test]
fn the_permission_rules_card_adds_refuses_edits_and_deletes_rules_with_undo() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { folder: Some(PathBuf::from("/work/api")), ..Config::default() });
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "more");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "menu:1:Library");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "group-tab:rules");
    settle(&mut ui, &mut shell);
    settle(&mut ui, &mut shell);
    assert!(shell.top().rules && on(&ui, "rules-note") && on(&ui, "rules-group:deny") && on(&ui, "rules-group:allow") && on(&ui, "rules-add-add"));
    let typed = |ui: &mut Ui, shell: &mut Shell, text: &str| {
        ui.set_input(shell.top().input, text);
        frame(ui, shell, vec![Key::Named(NamedKey::Enter)]);
    };
    click(&mut ui, &mut shell, "rules-add-add");
    settle(&mut ui, &mut shell);
    assert!(on(&ui, "rules-pattern") && ui.access.iter().any(|a| a.key == "rules-new-scope" && a.label.starts_with("In api")), "a new rule starts in the card's folder");
    typed(&mut ui, &mut shell, "Write(src/**)");
    assert!(!shell.notice_ok && shell.notice.as_deref() == Some("Use Edit(…): Edit rules cover every file change") && shell.rules.is_empty(), "an invalid pattern is refused with the reason");
    click(&mut ui, &mut shell, "rules-new-verdict");
    click(&mut ui, &mut shell, "rules-new-verdict");
    click(&mut ui, &mut shell, "rules-new-scope");
    typed(&mut ui, &mut shell, "Bash(cargo test:*)");
    settle(&mut ui, &mut shell);
    assert_eq!(shell.rules, [crate::rules::Rule { verdict: crate::rules::Verdict::Allow, pattern: "Bash(cargo test:*)".into(), folder: None }]);
    assert!(on(&ui, "rule:0") && on(&ui, "rules-add-add"));
    click(&mut ui, &mut shell, "rule:0-edit");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "rules-new-verdict");
    click(&mut ui, &mut shell, "rules-new-scope");
    typed(&mut ui, &mut shell, "Bash(rm:*)");
    assert_eq!(shell.rules, [crate::rules::Rule { verdict: crate::rules::Verdict::Deny, pattern: "Bash(rm:*)".into(), folder: Some(PathBuf::from("/work/api")) }], "editing replaces the rule");
    settle(&mut ui, &mut shell);
    click(&mut ui, &mut shell, "rule:0-delete");
    assert!(shell.rules.is_empty() && shell.notice.as_deref() == Some("Deleted the rule Bash(rm:*)"));
    shell.take_back(&mut ui);
    assert_eq!(shell.rules.len(), 1, "Undo puts it back");
}

#[test]
fn an_enlarged_picture_takes_the_keys_and_esc_or_a_click_beside_it_closes_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, Vec::new());
    let open = |ui: &mut Ui| ui.viewer = Some(crate::ui::media::Viewer::new(vec!["a.png".into(), "b.png".into()], 0));
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    open(&mut ui);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight), Key::Text("/".into())]);
    assert!(ui.viewer.as_ref().is_some_and(|v| v.at == 1) && has(&ui, "viewer") && has(&ui, "viewer-next") && has(&ui, "viewer-open"));
    assert!(!shell.prompt_open(), "what is typed does not reach the window behind");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.viewer.is_none() && !has(&ui, "viewer"), "Esc closes it");
    open(&mut ui);
    frame(&mut ui, &mut shell, Vec::new());
    ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(20.0, 20.0)), true);
    shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
    ui.end();
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(ui.viewer.is_none(), "and so does a click beside the picture");
}
