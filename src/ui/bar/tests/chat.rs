use super::*;

#[test]
fn a_row_opened_by_hand_is_still_open_after_another_chat_was_on_screen() {
    use crate::agents::{Message, Step};
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-6".into(), mode: String::new() });
        store.apply(id, AgentEvent::Text(Message { text: "done".into(), ..Default::default() }));
        store.apply(id, AgentEvent::Step(Step { tool: "Bash".into(), arg: "ls".into(), id: format!("{id}1"), ..Default::default() }));
    }
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { expand_steps: false, ..Config::default() });
    let show = |ui: &mut Ui, shell: &mut Shell, id: &str| {
        shell.open_aimed_with(ui, id.into(), "");
        (0..60).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        ui.access.iter().find(|n| n.key.starts_with("stretch:")).map(|n| (n.label.clone(), n.rect)).expect("a folded row")
    };
    let (label, at) = show(&mut ui, &mut shell, "a");
    assert_eq!(label, "Show 1 tool call");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + 4.0, at.y + at.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    (ui.input.cursor, ui.input.pressed) = (None, false);
    assert_eq!(show(&mut ui, &mut shell, "b").0, "Show 1 tool call", "another chat has rows of its own");
    assert_eq!(show(&mut ui, &mut shell, "a").0, "Hide 1 tool call");
}

#[test]
fn a_folding_row_takes_its_share_of_the_height_and_moves_the_rows_under_it() {
    assert_eq!(fold_tops(&[1.0, 0.5, 0.5, 1.0], 32.0), (vec![(0.0, 32.0), (32.0, 32.0), (64.0, 0.0), (64.0, 32.0)], 96.0));
    assert_eq!(fold_tops(&[1.0, 0.25, 0.25, 0.25, 0.25, 1.0], 32.0).0[1..5], [(32.0, 32.0), (64.0, 0.0), (96.0, 0.0), (128.0, 0.0)], "the run shows from its top, rows keep their places");
}

#[test]
fn an_empty_scene_says_how_to_start_until_a_card_opens() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.access.iter().any(|a| a.key == "empty-hint"));
    shell.toggle_settings(&mut ui);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!ui.access.iter().any(|a| a.key == "empty-hint"), "hidden while a card is open");
}

#[test]
fn allow_click_answers_after_its_animation() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    let p = crate::agents::Permission { request_id: "r".into(), tool: "Write".into(), description: "x".into(), input: serde_json::json!({}), tool_use: String::new(), suggestions: Default::default() };
    store.apply("a", AgentEvent::Permission(Some(p)));
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let allow = ui.access.iter().find(|a| a.key == "allow").map(|a| a.rect).unwrap();
    assert!(allow.w > 40.0 && !ui.quads.iter().any(|q| q.extra[0] == 1.0), "a button with its word, and no beam while it waits");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(allow.x + allow.w * 0.5, allow.y + allow.h * 0.5)), true);
    assert!(frame_with(&mut ui, &mut shell, Vec::new(), &store, true).is_none(), "the press plays first");
    let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    assert!(matches!(answer, Some(Action::Answer(id, true, None)) if id == "a"));

    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    ui.input.cursor = None;
    let deny = vec![Key::Shortcut("Ctrl+N".into())];
    assert!(frame_with(&mut ui, &mut shell, deny, &store, true).is_none());
    let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    assert!(matches!(answer, Some(Action::Answer(id, false, None)) if id == "a"), "Ctrl+N denies");
    let stop = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+.".into())], &store, true);
    assert!(matches!(stop, Some(Action::Stop(id)) if id == "a"), "Ctrl+. stops a live agent");
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+.".into())], &store, false).is_none(), "nothing to stop without a driver");
    store.apply("a", AgentEvent::Permission(None));
    (0..10).for_each(|_| _ = frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    assert!(ui.quads.iter().any(|q| q.extra[0] == 1.0), "an open chat whose agent is working wears the beam");
}

#[test]
fn always_allow_answers_with_the_suggested_rule_and_allow_once_does_not() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    let rule = serde_json::json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}], "behavior": "allow", "destination": "localSettings"});
    let suggestions = serde_json::json!([rule, {"type": "setMode", "mode": "acceptEdits", "destination": "session"}]);
    let p = Permission { request_id: "r".into(), tool: "Bash".into(), description: "x".into(), input: serde_json::json!({"command": "npm test"}), tool_use: String::new(), suggestions };
    store.apply("a", AgentEvent::Permission(Some(p)));
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let always = ui.access.iter().find(|a| a.key == "always").expect("a rule to keep shows the button");
    assert_eq!(always.label, "Always allow Bash(npm test:*) in this folder");
    let at = always.rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    let Some(Action::Respond(_, sent)) = answer else { panic!("Always allow answers with the rule") };
    assert_eq!(sent["updatedPermissions"], serde_json::json!([rule]), "the rule only, not the mode switch offered beside it");
    assert_eq!((sent["behavior"].as_str(), sent["updatedInput"]["command"].as_str()), (Some("allow"), Some("npm test")));
    ui.input.cursor = None;
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Y".into())], &store, true);
    let once = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    assert!(matches!(once, Some(Action::Answer(_, true, None))), "the Allow hotkey still allows once");
}

#[test]
fn focus_mode_fills_the_window_with_the_chat_and_puts_it_back_exactly() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().offset = Vec2::new(-120.0, 40.0);
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    settle(&mut ui, &mut shell);
    let (before, expanded) = (shell.top().rect, shell.top().expanded);
    shell.sessions.open = true;
    let key = shell.config.key("focus").to_string();
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut(key)], &store, true);
    settle(&mut ui, &mut shell);
    assert!(shell.zoomed());
    assert_eq!(shell.top().rect, Rect::new(12.0, super::super::super::CAPTION + 12.0, 1280.0 - 24.0, 800.0 - 88.0 - super::super::super::CAPTION - 12.0), "the chat fills the window above the bar");
    assert!(!shell.sessions.open, "the session list is hidden");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    settle(&mut ui, &mut shell);
    assert!(!shell.zoomed() && shell.prompt_open(), "Esc leaves focus mode and keeps the chat open");
    assert_eq!((shell.top().rect, shell.top().expanded, shell.sessions.open), (before, expanded, true));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+O".into())], &store, true);
    settle(&mut ui, &mut shell);
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+O".into())], &store, true);
    settle(&mut ui, &mut shell);
    assert_eq!(shell.top().rect, before, "the hotkey leaves it too");
}

#[test]
fn dragging_the_header_moves_the_agent_panel() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let grab = Vec2::new(shell.top().handle.x + 40.0, shell.top().handle.y + 10.0);
    (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(grab), true, true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    ui.input.cursor = Some(grab + Vec2::new(-120.0, 60.0));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(shell.top().offset, Vec2::new(-120.0, 60.0));
    assert!(shell.prompt_open());
    ui.input.cursor = Some(Vec2::new(-5000.0, -5000.0));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.top().handle.x >= 0.0 && shell.top().handle.y >= 0.0, "the panel stays in the window");
}

#[test]
fn esc_closes_a_working_chat_without_stopping_it_and_enter_holds_the_message() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Text("later".into())], &store, true);
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true).is_none());
    assert_eq!(shell.queued.get("a").map(String::as_str), Some("later"));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(ui.access.iter().any(|a| a.key == "held" && a.label == "Held until this turn ends: later") && ui.access.iter().any(|a| a.key == "held:Send now"));
    let edit = ui.access.iter().find(|a| a.key == "held:Edit").map(|a| a.rect).expect("the held message shows above the box");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(edit.x + edit.w * 0.5, edit.y + edit.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    (ui.input.cursor, ui.input.pressed) = (None, false);
    assert!(shell.queued.is_empty() && ui.inputs[shell.top().input].text() == "later", "Edit puts the held message back in the box");
    frame_with(&mut ui, &mut shell, vec![Key::Text(" now".into())], &store, true);
    ui.input.mods = winit::keyboard::ModifiersState::CONTROL;
    let sent = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    ui.input.mods = winit::keyboard::ModifiersState::empty();
    assert!(matches!(&sent, Some(Action::Send(id, t)) if id == "a" && t == "later now"), "Ctrl+Enter sends it at once");
    let esc = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    assert!(esc.is_none() && !shell.prompt_open(), "Esc closes the chat and leaves the agent working: only the stop key stops it");
}

#[test]
fn notices_fade_after_three_seconds() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let store = Store::default();
    shell.notice = Some("Could not send".into());
    (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(shell.notice.is_some(), "still shown after two seconds");
    (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(shell.notice.is_none(), "gone after the fade");
    let mut dots = |said: &str| {
        (shell.notice_ok, shell.notice) = (true, Some(said.into()));
        drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        ui.quads.len()
    };
    let (busy, done) = (dots("Signing in to linear in your browser…"), dots("Signed in to linear"));
    assert!(busy > done + 50, "a notice still under way shows the orb: {busy} {done}");
    (shell.notice_ok, shell.notice) = (false, Some("A long reason that needs room ".repeat(12)));
    drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    let at = ui.access.iter().find(|n| n.key == "notice").unwrap().rect;
    assert!(at.x >= 16.0 && at.x + at.w <= ui.size.x - 16.0 && at.h > 30.0, "a long one wraps inside the window");
    assert!(at.x > ui.size.x * 0.5 && at.y < ui.size.y * 0.5, "at the top right");
    ui.input.cursor = Some(Vec2::new(at.x + 4.0, at.y + 4.0));
    (0..300).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(shell.notice.is_some(), "it stays under the pointer");
    ui.input.cursor = None;
    for said in ["one", "two", "three", "four"] {
        (shell.notice_ok, shell.notice) = (true, Some(said.into()));
        (0..20).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    }
    let place = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| (n.label.clone(), n.rect.y));
    let (front, behind) = (place(&ui, "notice").unwrap(), place(&ui, "notice:1").unwrap());
    assert!(front.0 == "four" && behind.0 == "three" && place(&ui, "notice:3").is_none(), "three at most, the newest in front");
    assert!(front.1 - behind.1 < 20.0, "the older ones peek out above it: {front:?} {behind:?}");
    let at = ui.access.iter().find(|n| n.key == "notice").unwrap().rect;
    ui.input.cursor = Some(Vec2::new(at.x + 4.0, at.y + 4.0));
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(place(&ui, "notice").unwrap().1 - place(&ui, "notice:1").unwrap().1 > 40.0, "and fan out under the pointer");
}

#[test]
fn a_chat_header_shows_its_mode_and_specialization_before_the_title() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    let head = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| (n.rect.x, n.label.clone()));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(head(&ui, "head-mode").is_none() && head(&ui, "head-role").is_none());
    shell.moded.insert("a".into(), "eco".into());
    let id = crate::roles::ROLES[1].id;
    shell.roled.insert("a".into(), (id.into(), String::new()));
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let (mode, role) = (head(&ui, "head-mode").unwrap(), head(&ui, "head-role").unwrap());
    assert!(mode.0 < role.0 && mode.1.starts_with("Eco") && role.1.ends_with(crate::roles::ROLES[1].name));
}

#[test]
fn ctrl_r_searches_sent_prompts() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    for said in ["fix the tests", "add a button", "run the tests again"] {
        frame_with(&mut ui, &mut shell, vec![Key::Text(said.into())], &store, true);
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    }
    let input = shell.top().input;
    frame_with(&mut ui, &mut shell, vec![Key::Text("Tests".into())], &store, true);
    let mut search = || {
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+R".into())], &store, true);
        ui.inputs[input].text()
    };
    assert_eq!(search(), "run the tests again");
    assert_eq!(search(), "fix the tests");
    assert_eq!(search(), "fix the tests", "no older match keeps the last one");
}

#[test]
fn at_picks_files_by_fuzzy_match() {
    let files: Vec<String> = ["src/ui/bar.rs", "src/main.rs", "docs/bar-notes.md", "README.md"].map(String::from).into();
    assert_eq!(fuzzy(&files, "bar"), ["@src/ui/bar.rs", "@docs/bar-notes.md"]);
    assert_eq!(fuzzy(&files, "smn"), ["@src/main.rs"]);
}

#[test]
fn up_arrow_recalls_sent_prompts() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    for said in ["first", "second"] {
        frame_with(&mut ui, &mut shell, vec![Key::Text(said.into())], &store, true);
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    }
    let input = shell.top().input;
    let mut press = |key| {
        frame_with(&mut ui, &mut shell, vec![Key::Named(key)], &store, true);
        ui.inputs[input].text()
    };
    assert_eq!(press(NamedKey::ArrowUp), "second");
    assert_eq!(press(NamedKey::ArrowUp), "first");
    assert_eq!(press(NamedKey::ArrowUp), "first");
    assert_eq!(press(NamedKey::ArrowDown), "second");
    assert_eq!(press(NamedKey::ArrowDown), "");
    store.apply("b", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("b", AgentEvent::Text(Message { user: true, text: "typed in a terminal".into(), thinking: false, id: None, ..Default::default() }));
    shell.open_aimed(&mut ui, "b".into());
    let input = shell.top().input;
    let mut up = || {
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)], &store, true);
        ui.inputs[input].text()
    };
    assert_eq!([up(), up(), up()], ["second", "first", "typed in a terminal"], "a session's own prompts sit behind the ones sent from Nova");
}

#[test]
fn aimed_prompt_sends_stays_open_and_expands() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Text("go on".into())], &store, true).is_none());
    let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && text == "go on"));
    assert!(shell.prompt_open() && ui.inputs[shell.top().input].text().is_empty());

    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)], &store, true);
    assert!(!shell.top().expanded, "Tab moves focus and does not fold the card");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Z".into())], &store, true);
    assert!(shell.top().expanded);

    let mut say = |store: &Store| {
        frame_with(&mut ui, &mut shell, vec![Key::Text("again".into())], store, false);
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], store, false)
    };
    assert!(matches!(say(&store), Some(Action::Send(id, text)) if id == "a" && text == "again"), "an ended session resumes");

    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    assert!(say(&store).is_none(), "a session busy elsewhere queues the message");
    assert!(frame_with(&mut ui, &mut shell, vec![], &store, false).is_none(), "and holds it while busy");
    store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
    let sent = frame_with(&mut ui, &mut shell, vec![], &store, false);
    assert!(matches!(sent, Some(Action::Send(_, text)) if text == "again"), "once idle the queued message is sent");
}

#[test]
fn prompt_types_completes_and_launches() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.latest_commands = vec![("clear".into(), "Clear the chat".into()), ("review".into(), String::new())];
    shell.open_prompt(&mut ui, "/");
    assert!(frame(&mut ui, &mut shell, vec![Key::Text("rev".into())]).is_none());
    assert!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)]).is_none());
    assert_eq!(ui.inputs[shell.top().input].text(), "/review ");
    assert!(frame(&mut ui, &mut shell, vec![Key::Text("now".into())]).is_none());
    let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(action, Some(Action::Launch(p)) if p == "/review now"));
    assert!(!shell.prompt_open());
    shell.open_prompt(&mut ui, "/mcp disable context7");
    let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(action, Some(Action::Slash(None, name, args)) if name == "mcp" && args == "disable context7"), "Nova answers its own commands");
}

#[test]
fn text_typed_in_the_same_frame_as_enter_is_sent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_prompt(&mut ui, "");
    let keys = vec![Key::Text("hel".into()), Key::Text("l".into()), Key::Text("o".into()), Key::Named(NamedKey::Enter)];
    let action = frame(&mut ui, &mut shell, keys);
    assert!(matches!(action, Some(Action::Launch(p)) if p == "hello"));
}

#[test]
fn escape_and_outside_click_close_the_prompt() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_prompt(&mut ui, "");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(!shell.prompt_open());
    shell.open_prompt(&mut ui, "");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(5.0, 5.0)), true);
    frame(&mut ui, &mut shell, Vec::new());
    assert!(!shell.prompt_open());
}

#[test]
fn with_vim_keys_escape_leaves_insert_mode_before_it_closes_the_prompt() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { vim: true, ..Config::default() });
    shell.open_prompt(&mut ui, "");
    frame(&mut ui, &mut shell, vec![Key::Text("hello".into())]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
    assert!(shell.prompt_open() && ui.inputs[shell.top().input].text() == "hello", "Esc goes to normal mode, where x at the line's end deletes nothing");
    frame(&mut ui, &mut shell, vec![Key::Text("0".into())]);
    frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
    assert_eq!(ui.inputs[shell.top().input].text(), "ello");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(!shell.prompt_open(), "Esc in normal mode closes the prompt as before");
}

#[test]
fn a_card_dropdown_closes_on_escape_before_its_card_and_with_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![], &store, true);
    let open = |shell: &Shell| shell.card_menu.as_ref().is_some_and(|m| !m.2.closing);
    let menu = || Some(("a".to_string(), Rect::new(600.0, 300.0, 30.0, 30.0), Menu::default()));
    shell.card_menu = menu();
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    assert!(!open(&shell) && shell.prompt_open(), "the first Esc closes the dropdown, not the card");
    shell.card_menu = menu();
    shell.dismiss();
    frame_with(&mut ui, &mut shell, vec![], &store, true);
    assert!(!open(&shell), "closing the card closes its dropdown");
}

#[test]
fn pinned_chats_come_back_when_nova_opens_again() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    shell.reopen = Some((vec!["a".into(), "gone".into()], 0.02));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.panels.is_empty() && shell.sessions.pinned_chats() == ["a", "gone"], "a chat not listed yet is waited for");
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.top().pinned && shell.top().aim.as_deref() == Some("a") && !shell.prompt_open(), "it opens pinned and takes no keys");
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(shell.sessions.pinned_chats(), ["a"], "a deleted chat is given up on");
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.sessions.pinned_chats().is_empty(), "a closed chat stays closed");
}

#[test]
fn a_pinned_chat_stays_open_beside_another_and_closing_fades_out() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    }
    let centre = |r: Rect| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
    let click = |ui: &mut Ui, shell: &mut Shell, at: Vec2| {
        (ui.input.cursor, ui.input.pressed) = (Some(at), true);
        frame_with(ui, shell, Vec::new(), &store, true);
    };
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Text("draft".into())], &store, true);
    let pin = ui.access.iter().find(|a| a.key == "pin").map(|a| centre(a.rect)).unwrap();
    click(&mut ui, &mut shell, pin);
    click(&mut ui, &mut shell, Vec2::new(5.0, 5.0));
    assert!(!shell.prompt_open() && !shell.holds_clicks() && !shell.top().closing, "pinned, it only loses focus");

    shell.open_aimed(&mut ui, "b".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(shell.panels.len(), 2);
    assert!(shell.top().offset != Vec2::ZERO, "the second chat opens beside the first");
    assert!(ui.access.iter().any(|a| a.key == "prompt@a") && ui.access.iter().any(|a| a.key == "prompt"));

    click(&mut ui, &mut shell, Vec2::new(5.0, 5.0));
    assert!(shell.top().closing && shell.panels.len() == 2, "the unpinned chat plays its exit");
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert_eq!(shell.panels.len(), 1);

    let a = shell.top().rect;
    click(&mut ui, &mut shell, Vec2::new(a.x + a.w * 0.5, a.y + a.h - 6.0));
    assert!(shell.prompt_open(), "a click focuses the pinned chat");
    assert_eq!(ui.inputs[shell.top().input].text(), "draft");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    assert!(shell.top().closing, "Escape closes even a pinned chat");
}

#[test]
fn a_new_tab_starts_its_slide_in_the_frame_it_is_picked() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { tools_in_messages: false, ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
    assert_eq!(shell.top().tab_glide.left(), 0.0);
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())], &store, true);
    assert_eq!((shell.top().tab, shell.top().tab_glide.left()), (1, 1.0), "its content does not show in place for a frame first");
}

#[test]
fn an_open_chat_keeps_one_size_on_every_tab() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    let say = |store: &mut Store, i: usize| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() }));
    say(&mut store, 0);
    shell.open_aimed(&mut ui, "a".into());
    let mut on = |store: &Store, tab: &str| {
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut(tab.into())], store, true)));
        shell.top().rect
    };
    let short = on(&store, "Ctrl+1");
    for tab in ["Ctrl+2", "Ctrl+3", "Ctrl+4"] {
        assert_eq!(on(&store, tab), short, "{tab}");
    }
    (1..12).for_each(|i| say(&mut store, i));
    assert!(on(&store, "Ctrl+1").h > short.h, "more messages grow the card");
}

#[test]
fn ctrl_f_searches_the_chat_and_steps_through_the_matches() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
    shell.open_aimed(&mut ui, "a".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
    let found = |ui: &Ui| ui.access.iter().find(|n| n.key == "find-field").and_then(|n| n.value.clone());
    assert_eq!(found(&ui), None, "no search bar until it is asked for");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("LINE 1".into())], &store, true);
    assert_eq!(found(&ui).as_deref(), Some("LINE 1, 1 of 3"), "case is ignored and the newest match comes first");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert_eq!(found(&ui).as_deref(), Some("LINE 1, 3 of 3"));
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(ui.access.iter().any(|n| n.label == "line 1"), "the chat scrolls to the match");
    assert!(ui.inputs[shell.top().input].text().is_empty(), "typing goes to the search, not the message box");
    frame_with(&mut ui, &mut shell, vec![Key::Text("x".into())], &store, true);
    assert_eq!(found(&ui).as_deref(), Some("LINE 1x, No matches"));
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(found(&ui).is_none() && !shell.top().closing, "Esc closes the search and leaves the chat open");
    store.apply("a", AgentEvent::Text(Message { text: "Line 1 and `line 1` twice".into(), ..Default::default() }));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("line 1".into())], &store, true);
    assert_eq!(found(&ui).as_deref(), Some("line 1, 1 of 5"), "each match counts, not each message");
}

#[test]
fn scrolling_up_loads_a_chat_back_to_its_first_message() {
    let (mut ui, mut shell, mut store) = long_chat();
    assert_eq!(settle(&mut ui, &mut shell, &mut store, 20), 0, "nothing older loads while the chat is at its end");
    shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
    assert_eq!(settle(&mut ui, &mut shell, &mut store, 1), 1, "near the top one part loads, not the whole chat");
    assert_eq!(store.get("s").unwrap().messages.len(), crate::agents::MESSAGES + OLDER_PART);
    for _ in 0..40 {
        shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
        settle(&mut ui, &mut shell, &mut store, 60);
    }
    assert!(store.get("s").unwrap().past.is_empty() && ui.access.iter().any(|n| n.label == "You: line 0"), "the first message is in view");
    store.apply("s", AgentEvent::Text(Message { text: "one more".into(), ..Default::default() }));
    assert_eq!(store.get("s").unwrap().messages.len(), 401, "a new message does not take the first one away while it is read");
    shell.panels.last_mut().unwrap().scroll.target = 0.0;
    settle(&mut ui, &mut shell, &mut store, 60);
    let a = store.get("s").unwrap();
    assert_eq!((a.messages.len(), a.past.len()), (crate::agents::MESSAGES, 401 - crate::agents::MESSAGES), "back at the end the older part is let go");
    assert!(a.past.iter().chain(&a.messages).take(4).map(|m| m.text.as_str()).eq(["line 0", "line 1", "line 2", "line 3"]), "in order");
}

#[test]
fn rows_off_screen_wait_for_a_spare_moment_and_never_move_the_ones_in_view() {
    let rows = |budget: std::time::Duration, widths: &[f32]| {
        let (mut ui, mut shell, mut store) = long_chat();
        for i in 0..80 {
            store.apply("s", AgentEvent::Text(Message { text: format!("Reply {i}. {}", "Words that wrap onto more lines. ".repeat(4 + i % 9)), ..Default::default() }));
        }
        ui.lay_budget = budget;
        for w in widths {
            for _ in 0..90 {
                ui.begin(Vec2::new(*w, 800.0), 1.0, 0.016);
                shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
        }
        let seen: Vec<_> = ui.access.iter().filter(|n| n.key.starts_with("row:")).map(|n| (n.key.clone(), n.rect.y, n.rect.h)).collect();
        (seen, ui.unsettled)
    };
    let widths = [1280.0, 700.0, 1000.0];
    let (whole, settled) = (rows(std::time::Duration::MAX, &widths), rows(std::time::Duration::MAX, &widths[2..]));
    let hurried = rows(std::time::Duration::ZERO, &widths);
    assert!(whole.0.len() > 1 && !whole.1 && hurried.1, "only the hurried chat still has rows to wrap");
    assert!(whole.0 == hurried.0 && whole.0 == settled.0, "{:?} {:?} {:?}", whole.0, hurried.0, settled.0);
}

#[test]
fn find_reaches_a_match_older_than_the_loaded_messages_and_loads_it() {
    let (mut ui, mut shell, mut store) = long_chat();
    let found = |ui: &Ui| ui.access.iter().find(|n| n.key == "find-field").and_then(|n| n.value.clone());
    let Some(Action::Older(id, n)) = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("walrus".into())], &store, true) else { panic!("the older match asks for its messages") };
    assert_eq!((id.as_str(), n), ("s", 40), "only the messages back to just before the match load");
    store.older(&id, n);
    settle(&mut ui, &mut shell, &mut store, 60);
    assert_eq!(found(&ui).as_deref(), Some("walrus, 1 of 2"), "the loaded match is counted once and the whole chat is searched");
    assert!(ui.access.iter().any(|n| n.label == "You: the walrus ask"), "the chat scrolls to the loaded match");
    let Some(Action::Older(id, n)) = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true) else { panic!("Enter goes on to the match near the start") };
    store.older(&id, n);
    settle(&mut ui, &mut shell, &mut store, 200);
    assert_eq!(found(&ui).as_deref(), Some("walrus, 2 of 2"));
    assert!(ui.access.iter().any(|n| n.label == "You: the walrus ask"));
}

#[test]
fn dragging_a_chat_edge_resizes_it_and_keeps_the_far_edge() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
    shell.open_aimed(&mut ui, "a".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
    let was = shell.top().rect;
    let mut drag = |at: Vec2, pressed: bool, down: bool| {
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        (shell.top().rect, shell.resize)
    };
    let corner = Vec2::new(was.x + was.w - 2.0, was.y + was.h - 2.0);
    assert_eq!(drag(corner, false, false), (was, Vec2::ONE), "hovering a corner offers a resize");
    assert_eq!(drag(corner - Vec2::new(18.0, 1.0), false, false).1, Vec2::ONE, "so does the edge beside the corner");
    assert_eq!(drag(corner - Vec2::new(8.0, 8.0), false, false).1, Vec2::ONE, "and the card just inside it");
    assert_eq!(drag(corner - Vec2::new(40.0, 1.0), false, false).1, Vec2::Y, "further along, the edge moves alone");
    assert_eq!(drag(corner - Vec2::new(18.0, 18.0), false, false).1, Vec2::ZERO, "and the inside of the card resizes nothing");
    drag(corner, true, true);
    let (now, _) = drag(corner + Vec2::new(100.0, 60.0), false, true);
    assert_eq!((now.x, now.y, now.w, now.h), (was.x, was.y, was.w + 100.0, was.h + 60.0));
    let (tiny, _) = drag(corner - Vec2::new(900.0, 900.0), false, true);
    assert!(tiny.w >= 360.0 && tiny.h < was.h && (tiny.x, tiny.y) == (was.x, was.y), "it stops at a least size");
    assert_eq!(drag(corner, false, false).1, Vec2::ZERO, "letting go ends the resize");
}

#[test]
fn a_collapsed_chat_opens_under_a_vertical_drag_and_a_chat_at_its_least_size_grows_at_once() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
    shell.open_aimed(&mut ui, "a".into());
    let mut drag = |at: Vec2, pressed: bool, down: bool| {
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        (shell.top().rect, shell.top().expanded, shell.resize)
    };
    let was = (0..40).map(|_| drag(Vec2::ZERO, false, false)).last().unwrap();
    let edge = Vec2::new(was.0.x + was.0.w * 0.5, was.0.y + was.0.h - 2.0);
    assert_eq!((drag(edge, false, false).2, was.1), (Vec2::Y, false), "a collapsed chat offers its bottom edge");
    drag(edge, true, true);
    let (open, expanded, _) = (0..60).map(|_| drag(edge + Vec2::new(0.0, 150.0), false, true)).last().unwrap();
    assert!(expanded, "dragging the edge down opens the history");
    assert_eq!((open.x, open.y, open.w, open.h), (was.0.x, was.0.y, was.0.w, was.0.h + 150.0), "and the edge follows the pointer");
    drag(edge, false, false);
    let corner = Vec2::new(open.x + open.w - 2.0, open.y + open.h - 2.0);
    drag(corner, true, true);
    drag(corner - Vec2::new(900.0, 900.0), false, true);
    let (tiny, ..) = drag(corner, false, false);
    let corner = Vec2::new(tiny.x + tiny.w - 2.0, tiny.y + tiny.h - 2.0);
    drag(corner, true, true);
    let (grown, ..) = drag(corner + Vec2::new(50.0, 40.0), false, true);
    assert_eq!((grown.x, grown.y, grown.w, grown.h), (tiny.x, tiny.y, tiny.w + 50.0, tiny.h + 40.0), "a drag far past the least size leaves no slack behind");
}

#[test]
fn a_short_chat_keeps_the_size_it_was_dragged_to() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Text(Message { user: true, text: "hi".into(), ..Default::default() }));
    shell.open_aimed(&mut ui, "a".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
    let mut drag = |at: Vec2, pressed: bool, down: bool, frames: usize| {
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        (1..frames).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        shell.top().rect
    };
    let was = drag(Vec2::ZERO, false, false, 60);
    let side = Vec2::new(was.x + was.w - 2.0, was.y + was.h * 0.5);
    drag(side, true, true, 1);
    assert_eq!(drag(side + Vec2::new(60.0, 0.0), false, true, 30).h, was.h, "a wider card is no taller");
    let wide = drag(Vec2::ZERO, false, false, 60);
    assert_eq!((wide.w, wide.h), (was.w + 60.0, was.h));
    let edge = Vec2::new(wide.x + wide.w * 0.5, wide.y + wide.h - 2.0);
    assert_eq!(drag(edge, true, true, 2).h, wide.h, "taking hold of the edge moves nothing");
    for dy in [40.0, 90.0] {
        assert_eq!(drag(edge + Vec2::new(0.0, dy), false, true, 2).h, wide.h + dy, "the edge follows the pointer");
    }
    assert_eq!(drag(Vec2::ZERO, false, false, 60).h, wide.h + 90.0, "letting go keeps the height");
}

#[cfg(windows)]
#[test]
fn a_file_link_in_a_message_opens_in_the_preview_tab_at_its_line() {
    let dir = std::env::temp_dir().join(format!("nova-link-tab-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src").join("a.rs"), "fn a() {}\nfn b() {}\n").unwrap();
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Text(Message { text: "src/a.rs:2".into(), ..Default::default() }));
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let r = ui.access.iter().find(|a| a.key == "row:0").unwrap().rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 10.0, r.y + 8.0)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    ui.input.pressed = false;
    assert!(shell.previews.shows("a") && shell.top().tab == 0 && ui.link.is_none(), "it opens beside the messages, not in the editor");
    let page = shell.previews.page("a").tab();
    assert_eq!((page.file.clone(), page.line), (Some(dir.join("src").join("a.rs")), 2));
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_clicked_in_the_files_tab_opens_beside_the_list_takes_typing_and_saves_with_ctrl_s() {
    let dir = std::env::temp_dir().join(format!("nova-files-tab-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let file = dir.join("src").join("a.rs");
    std::fs::write(&file, "fn a() {}\r\nfn b() {}\r\n").unwrap();
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::File { path: file.display().to_string(), added: 2, removed: 0, hunks: Vec::new() });
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_aimed(&mut ui, "a".into());
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, at: Option<&str>| {
        let r = at.map(|k| ui.access.iter().find(|a| a.key == k).map(|a| a.rect).unwrap_or_else(|| panic!("{k} is not on screen")));
        (ui.input.cursor, ui.input.pressed) = (r.map(|r| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), r.is_some());
        frame_with(ui, shell, keys, &store, true);
        ui.input.pressed = false;
        ui.access.iter().find(|a| a.key == "file-title").map(|a| a.label.clone())
    };
    step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+3".into())], None);
    (0..30).for_each(|_| _ = step(&mut ui, &mut shell, Vec::new(), None));
    step(&mut ui, &mut shell, Vec::new(), Some("row:0"));
    for _ in 0..200 {
        if shell.top().file.as_ref().is_some_and(|f| matches!(f.body, editor::Body::Text { .. })) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        step(&mut ui, &mut shell, Vec::new(), None);
    }
    assert_eq!(step(&mut ui, &mut shell, Vec::new(), None).as_deref(), Some(std::path::Path::new("src").join("a.rs").to_str().unwrap()), "the file opens with its path in the chat's folder");
    assert!(ui.access.iter().any(|a| a.key.starts_with("tree:")), "the list stays on the left");
    step(&mut ui, &mut shell, Vec::new(), Some("file-text"));
    assert!(shell.top().file.as_ref().is_some_and(|f| f.focus), "a click in the text gives it the keyboard");
    step(&mut ui, &mut shell, vec![Key::Text("x".into())], None);
    assert_eq!(step(&mut ui, &mut shell, Vec::new(), None), Some(format!("{}, edited", std::path::Path::new("src").join("a.rs").display())));
    assert_eq!(ui.inputs[shell.top().input].text(), "", "the message box got no keys");
    step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+S".into())], None);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains('x') && saved.matches("\r\n").count() == 2 && saved.matches('\n').count() == 2, "{saved:?}");
    assert_eq!((shell.notice.as_deref(), shell.notice_ok), (Some("Saved a.rs"), true));
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], None);
    assert!(shell.top().file.is_none() && !shell.top().closing, "Esc in the editor closes the file, and only the file");
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn words_starting_with_wide_characters_pass_through() {
    let text = "ok 😀 “quoted” 日本 \"open";
    assert_eq!(take_images(text), (text.to_string(), Vec::new()));
}

#[test]
fn slash_completion_matches_prefix_until_a_space() {
    let commands = ["clear", "compact", "review", "superpowers:brainstorming"].map(|c| (c.to_string(), format!("about {c}")));
    assert_eq!(matches(&commands, "/co"), ["/context\tShow what fills the context window", "/cost\tShow this session's cost and time", "/config\tOpen Settings", "/compact\tabout compact"], "Nova's own commands come first");
    assert_eq!(matches(&commands, "/cle"), ["/clear\tStart a new agent in this folder"], "and replace the CLI's");
    assert_eq!(matches(&commands, "/brain"), ["/superpowers:brainstorming\tabout superpowers:brainstorming"], "plugin commands match after their colon");
    assert_eq!(matches(&commands, "/").len(), 3 + crate::agents::slash::NATIVE.len());
    assert!(matches(&commands, "/clear").is_empty());
    assert!(matches(&[("plug:cost-report".into(), String::new())], "/cost").is_empty(), "a full name is not replaced by a longer one");
    assert!(matches(&commands, "/c x").is_empty());
    assert!(matches(&commands, "hello").is_empty());
}

#[test]
fn a_folder_without_commands_is_asked_for() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    assert_eq!(shell.want.take(), Some(PathBuf::new()), "the default folder is asked for at start");
    shell.open_prompt(&mut ui, "/");
    frame(&mut ui, &mut shell, Vec::new());
    assert_eq!(shell.want.take(), Some(PathBuf::new()));
    shell.commands.insert(PathBuf::new(), Vec::new());
    frame(&mut ui, &mut shell, Vec::new());
    assert!(shell.want.is_none(), "a folder already asked for is not asked again");
}

#[test]
fn ctrl_number_opens_a_history_tab() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), tools_in_messages: false, ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())], &store, true);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let tab = ui.access.iter().find(|a| a.key == "tab:1").expect("tabs are described once open");
    assert_eq!(tab.value.as_deref(), Some("selected"));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+Tab".into())], &store, true);
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+Tab".into())], &store, true);
    assert_eq!(shell.top().tab, TERMINAL_TAB, "previous tab wraps round");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Tab".into())], &store, true);
    assert_eq!(shell.top().tab, 0, "next tab wraps round");
}

#[test]
fn an_orbit_card_has_no_tabs_and_reaches_its_views_from_the_menu() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let wait = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        wait(ui, shell);
    };
    wait(&mut ui, &mut shell);
    assert!(!ui.access.iter().any(|a| a.key.starts_with("tab:")), "the messages show with no tab row");
    for (view, tab) in [("Files", 2), ("Diff", 3), ("Terminal", TERMINAL_TAB)] {
        press(&mut ui, &mut shell, "card-more");
        press(&mut ui, &mut shell, view);
        assert_eq!(shell.top().tab, tab, "{view}");
        press(&mut ui, &mut shell, "tab:0");
        assert_eq!(shell.top().tab, 0, "the back button goes to the messages");
    }
    wait(&mut ui, &mut shell);
    assert!(!ui.access.iter().any(|a| a.key.starts_with("tab:")));
}

#[test]
fn a_changed_file_opens_at_its_line_and_closing_it_goes_back_to_the_messages() {
    let dir = std::env::temp_dir().join(format!("nova-goto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (old, new): (String, String) = ((1..400).map(|n| format!("line {n}\n")).collect(), (1..400).map(|n| if n == 300 { "new\n".into() } else { format!("line {n}\n") }).collect());
    let path = dir.join("a.rs");
    std::fs::write(&path, &new).unwrap();
    let key = path.display().to_string();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "manual".into() });
    store.apply("a", AgentEvent::Text(Message { user: true, text: "go".into(), ..Default::default() }));
    store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "Edit".into(), arg: key.clone(), ..Default::default() }));
    store.apply("a", AgentEvent::File { path: key.clone(), added: 1, removed: 0, hunks: crate::agents::diff::hunks(&old, &new) });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let wait = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| {
        frame_with(ui, shell, Vec::new(), &store, true);
        std::thread::sleep(Duration::from_millis(2));
    });
    let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap_or_else(|| panic!("{key} is not on screen"));
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        (ui.input.cursor, ui.input.pressed) = (Some(at(ui, key)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        wait(ui, shell);
    };
    wait(&mut ui, &mut shell);
    for popup in [false, true] {
        if popup {
            (ui.input.cursor, ui.input.moved) = (Some(at(&ui, "changed-files")), true);
            wait(&mut ui, &mut shell);
            assert!(ui.access.iter().any(|a| a.key == "changed-file:0" && a.label == "a.rs +1"), "resting on the counts lists the files");
            press(&mut ui, &mut shell, "changed-file:0");
        } else {
            press(&mut ui, &mut shell, "step:0");
        }
        let f = shell.top().file.as_ref().expect("the file is open");
        assert!(shell.top().tab == 2 && f.key == key && ui.inputs[f.input].scroll() > 3000.0, "it opens at line 300: {}", ui.inputs[f.input].scroll());
        press(&mut ui, &mut shell, "file-close");
        assert!(shell.top().tab == 0 && shell.top().file.is_none(), "closing it goes back to the messages");
    }
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hover_info_shows_on_every_visible_card_whatever_has_the_focus() {
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "manual".into() });
    }
    store.apply("a", AgentEvent::File { path: "/work/a.rs".into(), added: 1, removed: 0, hunks: Vec::new() });
    let run = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>, strand: Option<&str>| (0..60).for_each(|_| {
        ui.begin(Vec2::new(1800.0, 900.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.moved) = (at, true);
        let hover = strand.map(|id| (id, Vec2::new(20.0, 100.0)));
        shell.build(ui, View { store: &store, now: 0, hover, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    });
    let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
    let spot = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap_or_else(|| panic!("{key} is not on screen"));

    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    shell.open_aimed(&mut ui, "a".into());
    run(&mut ui, &mut shell, None, None);
    shell.toggle_history(&mut ui);
    run(&mut ui, &mut shell, None, None);
    assert!(shell.open && shell.top().history && has(&ui, "changed-files@a"), "the usage history has the focus beside the chat");
    let files = spot(&ui, "changed-files");
    run(&mut ui, &mut shell, Some(files), None);
    assert!(has(&ui, "changed-file:0") && shell.top().history, "the chat's file list shows without taking the focus");
    let more = spot(&ui, "card-more");
    ui.begin(Vec2::new(1800.0, 900.0), 1.0, 0.016);
    (ui.input.cursor, ui.input.moved) = (Some(more), true);
    shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
    ui.end();
    assert!(!shell.files_open("a"), "it starts to go in the frame the pointer leaves");
    run(&mut ui, &mut shell, Some(more), None);
    assert!(!has(&ui, "changed-file:0") && ui.hint_from.is_some(), "it goes when the pointer leaves, and tooltips work there too");

    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.open_aimed(&mut ui, "a".into());
    run(&mut ui, &mut shell, None, Some("b"));
    assert!(has(&ui, "card:0"), "another strand shows its hover card while a chat is open");
    run(&mut ui, &mut shell, None, Some("a"));
    assert!(!has(&ui, "card:0"), "the open chat's own strand does not repeat it");
    shell.config.hover_tips = false;
    run(&mut ui, &mut shell, None, Some("b"));
    assert!(!has(&ui, "card:0"), "Hover tooltips off hides it");
    let files = spot(&ui, "changed-files");
    run(&mut ui, &mut shell, Some(files), None);
    assert!(has(&ui, "changed-file:0"));
    shell.toggle_settings(&mut ui);
    run(&mut ui, &mut shell, None, None);
    run(&mut ui, &mut shell, Some(files), None);
    assert!(shell.top().rect.contains(files) && !has(&ui, "changed-file:0"), "a card on top covers the control under it");
}

#[test]
fn a_narrow_chat_card_keeps_every_tab_inside_it() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), tools_in_messages: false, ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    for _ in 0..30 {
        ui.begin(Vec2::new(420.0, 800.0), 1.0, 0.016);
        let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
        shell.build(&mut ui, view);
        ui.end();
    }
    let tabs: Vec<Rect> = ui.access.iter().filter(|a| a.key.starts_with("tab:")).map(|a| a.rect).collect();
    assert_eq!(tabs.len(), inspect::TABS.len() - 1, "the preview is not a tab");
    assert!(tabs.iter().all(|t| t.w > 0.0 && t.x >= 0.0 && t.x + t.w <= 420.0), "{tabs:?}");
    assert!(tabs.windows(2).all(|w| w[0].x + w[0].w <= w[1].x + 8.0), "{tabs:?}");
}

#[test]
fn the_context_tab_shows_only_for_a_chat_that_started_a_subagent_with_shared_memory_on() {
    let dir = std::env::temp_dir().join(format!("nova-context-tab-{}", std::process::id()));
    crate::context::add(&dir, "decisions", "Use SQLite", "high", "claude-opus-5-5", crate::context::now()).unwrap();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { shared_memory: true, ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    store.tasks.insert("a".into(), (dir.clone(), false));
    shell.open_aimed(&mut ui, "a".into());
    let tabs = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("tab:")).map(|a| a.label.clone()).collect::<Vec<_>>();
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(!tabs(&ui).iter().any(|t| t.starts_with("Context")), "no subagent yet: {:?}", tabs(&ui));
    store.apply("a", AgentEvent::Subagent { id: "s".into(), title: "Look".into(), model: None });
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())], &store, true);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(tabs(&ui).iter().any(|t| t.starts_with("Context")) && shell.top().tab == inspect::CONTEXT_TAB);
    assert!(ui.access.iter().any(|a| a.label == "Task memory: Decisions"), "the task's files are listed");
    shell.config.shared_memory = false;
    (0..5).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(!tabs(&ui).iter().any(|t| t.starts_with("Context")), "off hides it");
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tool_calls_have_a_tab_only_when_they_are_not_in_messages() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let press = |ui: &mut Ui, shell: &mut Shell, key: Option<&str>| {
        let keys = key.map(|k| Key::Shortcut(shell.config.key(k).into())).into_iter().collect::<Vec<_>>();
        for keys in [keys].into_iter().chain((0..30).map(|_| Vec::new())) {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            ui.input.keys = keys;
            let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
            shell.build(ui, view);
            ui.end();
        }
        (shell.top().tab, ui.access.iter().any(|a| a.key == "tab:1"))
    };
    assert_eq!(press(&mut ui, &mut shell, None), (0, false));
    assert_eq!(press(&mut ui, &mut shell, Some("next_tab")), (2, false), "the next tab skips the hidden one");
    assert_eq!(press(&mut ui, &mut shell, Some("tools")), (0, false), "its key goes to Messages");
    shell.config.tools_in_messages = false;
    assert_eq!(press(&mut ui, &mut shell, Some("tools")), (1, true));
    shell.config.tools_in_messages = true;
    assert_eq!(press(&mut ui, &mut shell, None), (0, false));
}

#[test]
fn a_new_coordinator_starts_from_the_prompt_and_says_what_it_is() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.add_project("/work/api".into());
    let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame(ui, shell, Vec::new())));
    shell.open_lead(&mut ui, Path::new("/work/api"), "");
    settle(&mut ui, &mut shell);
    let target = |ui: &Ui| ui.access.iter().find(|a| a.key == "target").unwrap().label.clone();
    assert!(target(&ui).starts_with("New coordinator of api"), "{}", target(&ui));
    ui.set_input(shell.top().input, "ship it");
    assert!(matches!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]), Some(Action::Lead(f, p)) if f == Path::new("/work/api") && p == "ship it"));
    settle(&mut ui, &mut shell);
    shell.open_lead(&mut ui, Path::new("/work/api"), "");
    shell.open_prompt(&mut ui, "");
    settle(&mut ui, &mut shell);
    assert!(target(&ui).starts_with("New agent in"), "a plain new chat afterwards is a plain one");
}

#[test]
fn copying_follows_the_newest_selection_and_never_empties_the_clipboard() {
    let copied = || quote::COPIED.with(|c| c.borrow().clone());
    let copy = Key::Shortcut("Ctrl+C".into());
    let mut c = Chat::new();
    c.say(false, "First answer words");
    c.open();
    c.fill("box text", &[]);
    c.key(Key::Shortcut("Ctrl+A".into()));
    Ui::copy("before".into());
    c.select("row:0", 300.0);
    c.key(copy.clone());
    assert_eq!(copied(), "First answer words", "a new selection in the messages takes over from the box");
    c.key(Key::Shortcut("Ctrl+A".into()));
    Ui::copy("before".into());
    c.key(copy.clone());
    assert_eq!(copied(), "before", "the box copies its own selection");
    c.ui.set_input(c.shell.top().input, "");
    (0..70).for_each(|i| c.say(false, &format!("Message {i}")));
    c.rest();
    c.key(copy);
    assert_eq!(copied(), "before", "text that is no longer loaded copies nothing");
}

#[test]
fn a_selection_stays_on_its_message_when_one_is_slotted_in_above() {
    let mut c = Chat::new();
    ["Alpha one", "Bravo two", "Charlie three"].iter().for_each(|t| c.say(false, t));
    c.open();
    c.select("row:2", 300.0);
    for _ in 0..2 {
        c.store.agents.iter_mut().find(|a| a.id == "a").unwrap().slot(Message { text: "Late".into(), at: 15, ..Default::default() });
        c.rest();
    }
    c.key(Key::Shortcut("Alt+Q".into()));
    assert_eq!(c.shown().1, ["Charlie three"]);
    c.select("row:4", 300.0);
    c.key(Key::Shortcut("Alt+Q".into()));
    assert_eq!(c.shown().1, ["Charlie three", "Charlie three"], "a selection made after it is not moved");
}

#[test]
fn a_right_click_on_an_answer_works_while_the_users_own_text_is_selected() {
    let mut c = Chat::new();
    c.say(true, "my own question");
    c.say(false, "The answer");
    c.open();
    c.select("row:0", 60.0);
    c.right("row:1");
    assert_eq!(c.shell.quote_menu.as_ref().map(|m| m.3.as_str()), Some("The answer"));
}

#[test]
fn a_double_click_on_reply_is_one_click() {
    let mut c = Chat::laid("console");
    c.say(false, "First answer words");
    c.open();
    c.fill("", &[]);
    c.select("row:0", 60.0);
    let r = c.spot("reply");
    let at = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
    for double in [false, true] {
        c.ui.input.double = double;
        c.mouse(at, true, true);
        c.mouse(at, false, false);
        (0..8).for_each(|_| c.step(Vec::new()));
    }
    assert!(c.shown().1.len() == 1 && c.shell.compose && c.ui.selection.is_none(), "{:?}", c.shown());
    c.ui.input.double = false;
    c.mouse(at, true, true);
    assert!(!c.shell.compose, "a later click counts again");
}

#[test]
fn notes_on_a_page_go_out_with_the_message_but_not_with_a_command() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: false });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let mark = crate::marks::Mark { id: "m".into(), note: "smaller".into(), lines: vec!["Selector: #save".into()], ..Default::default() };
    shell.panels.last_mut().unwrap().marks = vec![mark];
    let input = shell.top().input;
    assert!(shell.drafts_now(&ui).iter().any(|d| d.1.marks.len() == 1), "a note is part of the draft");
    ui.set_input(input, "/clear");
    let ran = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert!(matches!(ran, Some(Action::Slash(_, name, args)) if name == "clear" && args.is_empty()) && shell.top().marks.len() == 1);
    shell.panels.last_mut().unwrap().marks[0].tab = 7;
    let sent = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    let Some(Action::Send(id, said)) = sent else { panic!("a note alone can be sent") };
    assert!(id == "a" && said.contains("Note 1: \"smaller\"\nSelector: #save"), "{said}");
    assert!(shell.top().marks.is_empty() && !shell.prompts.iter().any(|p| p.contains("Selector")), "sending clears the chips, and page data stays out of the prompt history");
}

#[test]
fn the_remote_hotkey_toggles_remote_control_for_the_focused_claude_chat() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    for (id, model) in [("a", "claude-opus-5-5"), ("b", "codex:gpt-6-luna")] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: model.into(), mode: "auto".into() });
    }
    let keys = || vec![Key::Shortcut("Alt+R".into())];
    assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none(), "no chat is focused");
    shell.open_aimed(&mut ui, "a".into());
    assert!(matches!(frame_with(&mut ui, &mut shell, keys(), &store, true), Some(Action::Remote(id)) if id == "a"));
    shell.open_aimed(&mut ui, "b".into());
    assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none(), "another provider's chat has no remote control");
}

#[test]
fn handoff_comes_from_the_card_menu_or_alt_g_once_and_only_when_the_chat_is_idle() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: String::new(), mode: String::new() });
    store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), store, true);
        ui.input.pressed = false;
        (0..30).map(|_| frame_with(ui, shell, Vec::new(), store, true)).fold(action, Option::or)
    };
    let enter = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| {
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
        let action = frame_with(ui, shell, keys, store, true);
        (0..30).map(|_| frame_with(ui, shell, Vec::new(), store, true)).fold(action, Option::or)
    };
    press(&mut ui, &mut shell, &store, "card-more");
    assert!(press(&mut ui, &mut shell, &store, "Handoff").is_none(), "the row opens the picker of where the new chat runs");
    assert!(ui.access.iter().any(|a| a.key == "heading:Claude"), "models sit under their provider's heading");
    let own = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.ends_with(", current")).map(|a| a.label.clone());
    assert!(own.is_some_and(|l| l.starts_with(&model_label(&shell.config.model))), "the chat's own model is ticked");
    assert!(matches!(enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)]), Some(Action::Handoff(id, None)) if id == "a"), "Enter keeps the chat's own model, as before");
    assert_eq!(shell.handoff.as_deref(), Some("a"));
    assert!(ui.access.iter().any(|a| a.label.contains("Writing the handoff summary")), "the chat shows the handoff is in progress");
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none() && shell.handoff_menu.is_none(), "a second request while one runs is ignored");
    shell.handoff = None;
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
    let other = enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::ArrowUp), Key::Named(NamedKey::Enter)]);
    assert!(matches!(other, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model != shell.config.model && to.account.is_none()), "another model is the fresh chat's destination");
    shell.handoff = None;
    shell.config.workflows = vec![crate::workflows::Rule { name: "Handoff".into(), trigger: crate::workflows::Trigger::Action(crate::workflows::Act::Handoff), model: "claude-haiku-5-5".into(), effort: String::new(), mode: String::new() }];
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
    let ruled = enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(ruled, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model == "claude-haiku-5-5"), "a Handoff workflow rule picks the model the picker starts on");
    shell.config.workflows.clear();
    shell.handoff = None;
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
    assert!(shell.handoff.is_none() && shell.notice.as_deref().is_some_and(|n| n.contains("Wait for this turn")), "a busy chat is refused with a notice");
}

#[test]
fn a_chat_stopped_on_a_limit_offers_the_next_usable_providers_of_the_ranking() {
    let mut ui = Ui::new();
    let config = Config { providers: vec!["codex".into(), "kiro".into()], provider_order: vec!["kiro".into(), "codex".into()], ..Config::default() };
    let mut shell = Shell::new(&mut ui, config);
    *shell.signed.1.lock().unwrap() = std::array::from_fn(|k| PROVIDERS[k].id == "codex");
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-fable-5-2".into(), mode: String::new() });
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(!ui.access.iter().any(|a| a.key.starts_with("limit-continue:")), "no chips before a limit");
    for e in [AgentEvent::Limited(Some(99)), AgentEvent::Failed("API error: rate limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
        store.apply("a", e);
    }
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let mut chips: Vec<(f32, &str)> = ui.access.iter().filter_map(|a| Some((a.rect.x, a.key.strip_prefix("limit-continue:")?))).collect();
    chips.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(chips.first().map(|c| c.1), Some("codex"), "Kiro ranks first but is signed out, and the chat's own Claude account ran out");
    assert!(chips.len() <= 2 && !chips.iter().any(|c| c.1 == "kiro" || c.1 == "claude"));
    assert!(ui.access.iter().any(|a| a.label.starts_with("Continue on Codex")));
    let r = ui.access.iter().find(|a| a.key == "limit-continue:codex").unwrap().rect;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    let action = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(matches!(action, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model.starts_with("codex:")), "the chip hands the chat to Codex");
}

#[test]
fn the_buttons_after_a_usage_limit_wrap_inside_the_card_at_any_width_and_zoom() {
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-fable-5-2".into(), mode: String::new() });
    for i in 0..40 {
        store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: "A line of the chat".into(), ..Default::default() }));
    }
    for e in [AgentEvent::Limited(Some(99)), AgentEvent::Failed("API error: you have reached your usage limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
        store.apply("a", e);
    }
    for (layout, w, h, scale) in [("orbit", 1280.0, 800.0, 1.0), ("orbit", 420.0, 700.0, 1.0), ("orbit", 1280.0, 1200.0, 2.0), ("console", 1280.0, 800.0, 1.0), ("console", 640.0, 800.0, 1.0), ("console", 900.0, 1400.0, 2.0)] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), providers: vec!["codex".into(), "antigravity".into()], ..Config::default() });
        *shell.signed.1.lock().unwrap() = [true; PROVIDERS.len()];
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        for _ in 0..120 {
            ui.begin(Vec2::new(w, h), scale, 0.016);
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
        let at = |key: &str| ui.access.iter().filter(|a| a.key.starts_with(key)).map(|a| a.rect).collect::<Vec<_>>();
        let (card, buttons) = (shell.top().rect, [at("limit-continue:"), at("error-retry"), at("error-log")].concat());
        assert_eq!(buttons.len(), 4, "{layout} {w} {scale}");
        let floor = [at("context-ring"), at("prompt").into_iter().filter(|_| layout == "orbit").collect()].concat().iter().map(|r| r.y).fold(card.y + card.h, f32::min);
        assert!(card.y >= 0.0 && card.y + card.h <= h, "{layout} {w} {scale}: {card:?}");
        for (i, r) in buttons.iter().enumerate() {
            assert!(r.x >= card.x && r.x + r.w <= card.x + card.w && r.y >= card.y && r.y + r.h <= floor, "{layout} {w} {scale}: {r:?} in {card:?} above {floor}");
            assert!(buttons[..i].iter().chain(&at("error").into_iter().filter(|e| e.w > r.w && !buttons.contains(e)).collect::<Vec<_>>()).all(|b| !b.overlaps(r)), "{layout} {w} {scale}: {r:?} overlaps in {buttons:?}");
        }
    }
}

#[test]
fn claude_in_chrome_flips_the_default_with_no_chat_and_the_open_chat_from_alt_b_or_its_menu() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    let keys = || vec![Key::Shortcut("Alt+B".into())];
    assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none() && shell.config.chrome, "no chat is open: new agents get it");
    shell.open_aimed(&mut ui, "a".into());
    assert!(matches!(frame_with(&mut ui, &mut shell, keys(), &store, true), Some(Action::Chrome(id)) if id == "a"));
    assert!(shell.config.chrome, "the default stays as it was");
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, true)).fold(action, Option::or)
    };
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    press(&mut ui, &mut shell, "card-more");
    assert!(matches!(press(&mut ui, &mut shell, "Claude in Chrome: on"), Some(Action::Chrome(id)) if id == "a"), "the menu says its state and flips it");
}

#[test]
fn a_chat_that_found_no_browser_says_so_in_its_menu_and_offers_to_connect() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { chrome: true, ..Config::default() });
    shell.repos.demo = Some(crate::agents::demo::repo());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "mcp__claude-in-chrome__navigate".into(), id: "t".into(), ..Default::default() }));
    store.apply("a", AgentEvent::Browser { call: "t".into(), said: "Browser extension is not connected.".into(), failed: true, at: 1 });
    let a = store.get("a").unwrap();
    let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
    let items = shell.card_items(&view, a, false);
    assert!(items.iter().any(|i| i.0.contains("Claude in Chrome: on, not connected")));
    let i = items.iter().position(|i| i.0.contains("Connect Chrome")).expect("one action to fix it");
    shell.card_run(&mut ui, a, Rect::default(), &items, i);
    assert_eq!(shell.notice.as_deref(), Some("The demo opens nothing"));
}

#[test]
fn pull_request_switches_and_reviews_work_from_the_card_menu_and_their_hotkeys() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { auto_merge: true, ..Config::default() });
    shell.repos.demo = Some(crate::agents::demo::repo());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, true)).fold(action, Option::or)
    };
    let scroll = |ui: &mut Ui, shell: &mut Shell| {
        let (mut seen, r) = (Vec::new(), ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| a.rect).expect("the menu is open"));
        for i in 0..40 {
            seen.extend(ui.access.iter().map(|a| a.key.clone()));
            (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), if i % 10 == 0 { -1.0 } else { 0.0 });
            frame_with(ui, shell, Vec::new(), &store, true);
        }
        ui.input.scroll = 100.0;
        (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        seen
    };
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    press(&mut ui, &mut shell, "card-more");
    let seen = scroll(&mut ui, &mut shell);
    for shown in ["Auto-fix CI: off", "Auto-merge when green: on", "Auto-send review comments: off", "Address review comments"] {
        assert!(seen.iter().any(|k| k.contains(shown)), "{shown} is in the menu, each switch starting from its Settings default");
    }
    for gone in [" Review", "Security review", "Make coordinator", "Preview"] {
        assert!(!seen.iter().any(|k| k.starts_with("menu:") && k.contains(gone)), "{gone} is not in the \u{22EF} menu");
    }
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    (0..20).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    press(&mut ui, &mut shell, "card-more");
    scroll(&mut ui, &mut shell);
    assert!(press(&mut ui, &mut shell, "Auto-fix CI: off").is_none() && shell.pilot.chats["a"].fix, "the menu flips the chat's switch");
    assert_eq!(shell.notice.as_deref(), Some("Auto-fix CI on for this chat"));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+M".into())], &store, true);
    assert!(!shell.pilot.chats["a"].merge && shell.config.auto_merge, "the hotkey flips the open chat, not the default");
    shell.pilot.chats.get_mut("a").unwrap().stopped = true;
    (0..10).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    press(&mut ui, &mut shell, "card-more");
    scroll(&mut ui, &mut shell);
    assert!(ui.access.iter().any(|a| a.key.contains("Auto-fix CI: stopped after 3 tries")), "the card marks a stopped auto-fix");
    ui.input.scroll = -100.0;
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+S".into())], &store, true), Some(Action::Work(id, text, _)) if id == "a" && text == "/security-review"));
    assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+R".into())], &store, true), Some(Action::Work(_, text, _)) if text == "/review"));
    shell.pilot.demo = true;
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+C".into())], &store, true);
    assert_eq!(shell.notice.as_deref(), Some("The demo sends nothing"), "the demo reads no comments");
    shell.open = false;
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+C".into())], &store, true);
    assert!(shell.config.auto_comments, "with no chat open the hotkey flips the default for new chats");
}

#[test]
fn a_chrome_site_card_names_the_site_and_always_keeps_it_in_the_folder() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    let site = |destination: &str| serde_json::json!({"type": "addRules", "rules": [{"toolName": "ClaudeInChromeDomain", "ruleContent": "example.com"}], "behavior": "allow", "destination": destination});
    let input = serde_json::json!({"url": "https://example.com"});
    let p = Permission { request_id: "r".into(), tool: "mcp__claude-in-chrome__navigate".into(), description: "Allow Claude in Chrome to navigate on example.com?".into(), input, tool_use: String::new(), suggestions: serde_json::json!([site("session")]) };
    store.apply("a", AgentEvent::Permission(Some(p)));
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
    assert!(label(&ui, "ask").starts_with("example.com"), "the site leads the request, not the tool name");
    assert_eq!([label(&ui, "allow"), label(&ui, "always"), label(&ui, "deny")], ["Allow example.com once, Ctrl+Y", "Always allow example.com in this folder", "Deny example.com, Ctrl+N"]);
    let at = ui.access.iter().find(|a| a.key == "always").map(|a| a.rect).unwrap();
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    let Some(Action::Respond(_, sent)) = answer else { panic!("Always allow answers with the site rule") };
    assert_eq!(sent["updatedPermissions"], serde_json::json!([site("localSettings")]), "a rule the CLI keeps, not one for this session only");
    (ui.input.cursor, ui.input.pressed) = (None, false);
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+N".into())], &store, true);
    let denied = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    assert!(matches!(denied, Some(Action::Answer(_, false, None))));
}

#[test]
fn a_short_chat_is_a_shorter_card_that_grows_with_its_messages() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    let say = |store: &mut Store, n: usize| (0..n).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
    say(&mut store, 2);
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Z".into())], &store, true);
    (0..90).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let short = shell.top().rect.h;
    say(&mut store, 40);
    (0..90).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(short < shell.top().rect.h, "{short} then {}", shell.top().rect.h);
}

#[test]
fn the_resume_offer_answers_resume_or_dismiss() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.resume_offer = Some("Nova closed unexpectedly while 2 chats were running".into());
    frame(&mut ui, &mut shell, Vec::new());
    assert!(ui.access.iter().any(|a| a.key == "resume-offer" && a.role == Role::Alert));
    for (key, resume) in [("dismiss-resume", false), ("resume-chats", true)] {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let did = frame(&mut ui, &mut shell, Vec::new());
        assert!(matches!(did, Some(Action::Interrupted(r)) if r == resume), "{key}");
        (ui.input.cursor, ui.input.pressed) = (None, false);
        frame(&mut ui, &mut shell, Vec::new());
    }
}

#[test]
fn retry_after_a_failed_start_is_offered_only_for_a_message_that_was_never_sent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: String::new() });
    store.apply("a", AgentEvent::Text(Message { user: true, text: "answered".into(), id: Some("1".into()), ..Default::default() }));
    store.apply("a", AgentEvent::Failed("Could not start the agent".into()));
    store.apply("a", AgentEvent::Status(crate::agents::Status::Error));
    let mut offered = |unsent| {
        store.agents[0].unsent = unsent;
        let a = store.agents[0].clone();
        shell.fixes(&ui, &store, &a, 0).iter().any(|f| f.key == "error-retry")
    };
    assert_eq!([offered(None), offered(Some(Vec::new())), offered(Some(vec![("2".into(), "waiting".into())]))], [true, false, true]);
}

#[test]
fn a_failed_chat_offers_its_cause_a_retry_and_the_log() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    store.apply("a", AgentEvent::Text(Message { user: true, text: "fix it".into(), thinking: false, id: None, ..Default::default() }));
    store.apply("a", AgentEvent::Failed("API error: overloaded".into()));
    store.apply("a", AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true });
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.rect));
    assert_eq!(node(&ui, "error").map(|n| n.0).as_deref(), Some("Failed: API error: overloaded"));
    let at = node(&ui, "error-retry").unwrap().1;
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
    let sent = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(matches!(sent, Some(Action::Send(id, text)) if id == "a" && text == "fix it"));
    (ui.input.cursor, ui.input.pressed) = (None, false);
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(node(&ui, "error").is_none(), "a chat that is working again has no error strip");
}

#[test]
fn a_pending_edit_opens_the_diff_tab_and_allow_sends_only_accepted_hunks() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    let new = old.replace("line 2\n", "line two\n").replace("line 18\n", "line eighteen\n");
    let input = serde_json::json!({"file_path": "Z:\\nowhere\\a.txt", "old_string": old, "new_string": new});
    let ask = Permission { request_id: "r".into(), tool: "Edit".into(), description: "a.txt".into(), input, tool_use: String::new(), suggestions: Default::default() };
    store.apply("a", AgentEvent::Permission(Some(ask)));
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert_eq!(shell.top().tab, 3, "a pending edit opens the Diff tab");
    let reject = ui.access.iter().find(|a| a.key == "hunk:0:reject").map(|a| a.rect).expect("each hunk can be rejected");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(reject.x + 4.0, reject.y + reject.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    (ui.input.cursor, ui.input.pressed) = (None, false);
    assert_eq!(shell.review.as_ref().map(|r| r.accepted.clone()), Some(vec![false, true]));
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Y".into())], &store, true);
    let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
    let Some(Action::Answer(id, true, Some(sent))) = answer else { panic!("Allow sends an edited input") };
    let text = sent["new_string"].as_str().unwrap_or_default();
    assert!(id == "a" && text.contains("line 2\n") && text.contains("line eighteen\n"), "only the accepted hunk is applied");
}

#[test]
fn edit_puts_the_message_in_the_box_and_enter_asks_the_rewind_question() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Text(Message { user: true, text: "fix the loader".into(), id: Some("u1".into()), ..Default::default() }));
    store.apply("a", AgentEvent::Text(Message { text: "Done.".into(), ..Default::default() }));
    shell.open_aimed_with(&mut ui, "a".into(), "my draft");
    let run = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| (0..30).fold(None, |got, i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, &store, false).or(got));
    let edit = |ui: &mut Ui, shell: &mut Shell| {
        run(ui, shell, Vec::new());
        let row = ui.access.iter().find(|n| n.key == "row:0").map(|n| n.rect).expect("the user's message shows");
        ui.input.cursor = Some(Vec2::new(row.x + 4.0, row.y + row.h * 0.5));
        run(ui, shell, Vec::new());
        let r = ui.access.iter().find(|n| n.key == "edit:0").map(|n| n.rect).expect("the user's message has an Edit button");
        ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
        run(ui, shell, Vec::new());
        ui.input.pressed = true;
        frame_with(ui, shell, Vec::new(), &store, false);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        run(ui, shell, Vec::new());
    };
    edit(&mut ui, &mut shell);
    assert_eq!(ui.inputs[shell.top().input].text(), "fix the loader");
    assert!(ui.access.iter().any(|n| n.key == "edit-cancel"), "the editing row shows with a Cancel");
    run(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert_eq!((ui.inputs[shell.top().input].text(), shell.top().editing.is_none()), ("my draft".to_string(), true), "Esc brings the draft back");
    edit(&mut ui, &mut shell);
    ui.set_input(shell.top().input, "fix the loader, gently");
    run(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(ui.access.iter().any(|n| n.key == "menu:0:Resend"), "Enter asks the rewind question");
    let r = ui.access.iter().find(|n| n.key == "menu:1:Resend and restore files").map(|n| n.rect).unwrap();
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    let picked = frame_with(&mut ui, &mut shell, Vec::new(), &store, false);
    assert!(matches!(picked, Some(Action::Rewind(id, at, true, Some(text))) if id == "a" && at == "u1" && text == "fix the loader, gently"));
    assert_eq!(ui.inputs[shell.top().input].text(), "my draft", "the draft comes back once the edit is sent");
}

#[test]
fn undo_this_turn_shows_only_for_a_finished_turn_that_changed_files_and_asks_before_it_writes() {
    let base = std::env::temp_dir().join(format!("nova-undo-ui-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&base);
    let (work, claude) = (base.join("work"), base.join("claude"));
    let (history, projects) = (claude.join("file-history").join("sess"), claude.join("projects").join("p"));
    [&work, &history, &projects].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
    let edited = work.join("edited.txt");
    std::fs::write(history.join("e@v1"), b"a\r\n").unwrap();
    std::fs::write(&edited, b"b\r\n").unwrap();
    let snap = |id: &str, files: Value| serde_json::json!({"type": "file-history-snapshot", "messageId": id, "snapshot": {"trackedFileBackups": files}}).to_string();
    let tracked = serde_json::json!({"edited.txt": {"backupFileName": "e@v1", "version": 1}});
    let lines = [
        snap("u0", tracked.clone()),
        snap("u1", tracked),
        serde_json::json!({"type": "user", "timestamp": "2099-01-01T00:00:00Z", "toolUseResult": {"filePath": edited.to_string_lossy()}}).to_string(),
    ];
    std::fs::write(projects.join("sess.jsonl"), lines.join("\n")).unwrap();
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.roots = vec![claude];
    let mut store = Store::default();
    store.apply("sess", AgentEvent::Init { source: Source::Spawned, folder: work.clone(), model: "m".into(), mode: "auto".into() });
    for (id, text) in [("u0", "look around"), ("u1", "fix it")] {
        store.apply("sess", AgentEvent::Text(Message { user: true, text: text.into(), id: Some(id.into()), ..Default::default() }));
        store.apply("sess", AgentEvent::Text(Message { text: "Done.".into(), ..Default::default() }));
    }
    shell.open_aimed_with(&mut ui, "sess".into(), "");
    let run = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| (0..30).fold(None, |got, i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, store, false).or(got));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|n| n.key.starts_with(key)).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
        run(ui, shell, store, Vec::new());
        ui.input.pressed = true;
        let got = frame_with(ui, shell, Vec::new(), store, false);
        ui.input.pressed = false;
        run(ui, shell, store, Vec::new()).or(got)
    };
    let open = |ui: &mut Ui, shell: &mut Shell, store: &Store, row: usize| {
        let r = ui.access.iter().find(|n| n.key == format!("row:{row}")).map(|n| n.rect).expect("the message shows");
        ui.input.cursor = Some(Vec2::new(r.x + 4.0, r.y + r.h * 0.5));
        run(ui, shell, store, Vec::new());
        press(ui, shell, store, &format!("rewind:{row}"));
        for _ in 0..200 {
            if shell.planning.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            run(ui, shell, store, Vec::new());
        }
        ui.access.iter().any(|n| n.key == "menu:2:Undo this turn's file changes")
    };
    let offered = |ui: &mut Ui, shell: &mut Shell, store: &Store, row: usize| {
        let shown = open(ui, shell, store, row);
        run(ui, shell, store, vec![Key::Named(NamedKey::Escape)]);
        shown
    };
    run(&mut ui, &mut shell, &store, Vec::new());
    assert!(!offered(&mut ui, &mut shell, &store, 0), "a turn that changed no files offers no undo");
    store.apply("sess", AgentEvent::Status(crate::agents::Status::Working));
    run(&mut ui, &mut shell, &store, Vec::new());
    assert!(!offered(&mut ui, &mut shell, &store, 2), "not while that turn still runs");
    store.apply("sess", AgentEvent::Status(crate::agents::Status::Waiting));
    store.apply("sess", AgentEvent::Model("codex:gpt-5".into()));
    run(&mut ui, &mut shell, &store, Vec::new());
    assert!(!offered(&mut ui, &mut shell, &store, 2), "not in another provider's chat");
    store.apply("sess", AgentEvent::Model("m".into()));
    assert!(open(&mut ui, &mut shell, &store, 2), "a finished turn that changed a file offers it");
    press(&mut ui, &mut shell, &store, "menu:2:Undo this turn");
    assert!(ui.access.iter().any(|n| n.key == "menu:3:edited.txt"), "the first click lists the files");
    assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n", "and writes nothing");
    let undone = press(&mut ui, &mut shell, &store, "menu:2:Click again");
    assert!(matches!(&undone, Some(Action::Undone(id, turns, paths, false)) if id == "sess" && turns == &["u1"] && paths == &[edited.clone()]));
    assert_eq!(std::fs::read(&edited).unwrap(), b"a\r\n");
    let back = press(&mut ui, &mut shell, &store, "undo");
    assert!(matches!(back, Some(Action::Undone(_, _, _, true))), "the notice's Undo brings the files back");
    assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n");
    assert!(open(&mut ui, &mut shell, &store, 2));
    press(&mut ui, &mut shell, &store, "menu:2:Undo this turn");
    press(&mut ui, &mut shell, &store, "menu:2:Click again");
    shell.undo = None;
    assert!(!open(&mut ui, &mut shell, &store, 2) && ui.access.iter().any(|n| n.key == "menu:2:Redo this turn's file changes"), "an undone turn offers its changes back after the notice is gone");
    assert!(matches!(press(&mut ui, &mut shell, &store, "menu:2:Redo this turn"), Some(Action::Undone(_, _, _, true))));
    assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n");
    _ = std::fs::remove_dir_all(base);
}

#[test]
fn plan_and_question_cards_answer_from_the_chat() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "plan".into() });
    let plan = serde_json::json!({"plan": "1. Split the loader\n2. Add tests"});
    store.apply("a", AgentEvent::Permission(Some(Permission { request_id: "p".into(), tool: "ExitPlanMode".into(), description: String::new(), input: plan, tool_use: String::new(), suggestions: Default::default() })));
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        action
    };
    let approved = press(&mut ui, &mut shell, &store, "plan:auto");
    assert!(matches!(&approved, Some(Action::Respond(id, r)) if id == "a" && r["updatedPermissions"][0]["mode"] == "acceptEdits"));

    let questions = serde_json::json!({"questions": [{"question": "Which?", "header": "Pick", "options": [{"label": "A"}, {"label": "B"}]}]});
    store.apply("a", AgentEvent::Permission(None));
    store.apply("a", AgentEvent::Permission(Some(Permission { request_id: "q".into(), tool: "AskUserQuestion".into(), description: String::new(), input: questions, tool_use: String::new(), suggestions: Default::default() })));
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(press(&mut ui, &mut shell, &store, "question:submit").is_none(), "nothing is sent before an answer");
    press(&mut ui, &mut shell, &store, "option:1");
    let sent = press(&mut ui, &mut shell, &store, "question:submit");
    assert!(matches!(&sent, Some(Action::Respond(_, r)) if r["updatedInput"]["answers"]["Which?"] == "B"));
    press(&mut ui, &mut shell, &store, "option:2");
    frame_with(&mut ui, &mut shell, vec![Key::Text("C".into())], &store, true);
    let typed = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert!(matches!(&typed, Some(Action::Respond(_, r)) if r["updatedInput"]["answers"]["Which?"] == "C"), "Enter in the Other field answers with its text");
    assert!(ui.inputs[shell.top().input].text().is_empty(), "the message box is left alone");
}

#[test]
fn two_open_chats_with_question_cards_each_keep_their_own_answer() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    let questions = serde_json::json!({"questions": [{"question": "Which?", "header": "Pick", "options": [{"label": "A"}, {"label": "B"}]}]});
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
        store.apply(id, AgentEvent::Permission(Some(Permission { request_id: format!("q{id}"), tool: "AskUserQuestion".into(), description: String::new(), input: questions.clone(), tool_use: String::new(), suggestions: Default::default() })));
        shell.open_aimed(&mut ui, id.into());
        shell.panels.last_mut().unwrap().pinned = true;
    }
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
        let r = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        (0..3).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
        action
    };
    press(&mut ui, &mut shell, &store, "option:1");
    let sent = press(&mut ui, &mut shell, &store, "question:submit");
    assert!(matches!(&sent, Some(Action::Respond(id, r)) if id == "b" && r["updatedInput"]["answers"]["Which?"] == "B"), "the top chat answers");
    shell.open_aimed(&mut ui, "a".into());
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    press(&mut ui, &mut shell, &store, "option:0");
    let sent = press(&mut ui, &mut shell, &store, "question:submit");
    assert!(matches!(&sent, Some(Action::Respond(id, r)) if id == "a" && r["updatedInput"]["answers"]["Which?"] == "A"), "the other chat answers too");
}

#[test]
fn a_collapsed_chat_names_the_todo_in_progress_or_else_the_last_tool_call() {
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    let current_step = |a: &Agent| super::super::current_step(a, "auto");
    assert_eq!(current_step(store.get("a").unwrap()), None, "no row before any work");
    store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "Bash".into(), arg: "cargo test\n  --all".into(), ..Default::default() }));
    assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Bash cargo test --all"));
    let todo = |status: &str, active: &str| crate::agents::Todo { id: status.into(), text: "Split the parser".into(), active: active.into(), status: status.into(), at: None };
    store.apply("a", AgentEvent::Todos(vec![todo("completed", ""), todo("in_progress", "Splitting the parser")]));
    assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Splitting the parser"));
    store.apply("a", AgentEvent::Todos(vec![todo("in_progress", "")]));
    assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Split the parser"));
}

#[test]
fn the_step_line_shows_what_the_setting_picks() {
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    let shown = |store: &Store, kind: &str| current_step(store.get("a").unwrap(), kind);
    assert!(STEP_TEXTS.iter().all(|c| shown(&store, c.1).is_none()), "nothing to show before any work");
    let call = |name: &str, input: Value| serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]}});
    store.apply_line("a", &call("Edit", serde_json::json!({"file_path": "C:\\work\\src\\main.rs"})));
    store.apply_line("a", &call("Bash", serde_json::json!({"command": "cargo test"})));
    store.apply_line("a", &serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "is_error": true, "content": "Exit code 101\nerror: test failed"}]}}));
    store.apply("a", AgentEvent::Text(Message { text: "Two tests fail.\n\nI will fix the **parser** first.".into(), ..Default::default() }));
    store.apply("a", AgentEvent::Todos(vec![crate::agents::Todo { id: "1".into(), text: "Fix".into(), active: "Fixing the parser".into(), status: "in_progress".into(), at: None }]));
    let all: Vec<_> = STEP_TEXTS.iter().map(|c| shown(&store, c.1).unwrap_or_default()).collect();
    assert_eq!(all, ["Fixing the parser", "Bash cargo test", "Edit main.rs", "I will fix the parser first.", "Exit code 101 error: test failed", ""]);
    assert_eq!(shown(&store, "unknown"), shown(&store, "auto"), "a value this version does not know falls back to the default");

    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.toggle_settings(&mut ui);
    shell.settings_tab = 1;
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    shell.panels.last_mut().unwrap().scroll.target = 280.0;
    (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    click(&mut ui, &mut shell, "step");
    assert!(shell.top().menu.is_some(), "the row opens a menu of choices");
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
    frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert_eq!(shell.config.step_text, "tool");
    (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    assert!(shell.top().menu.is_none() && shell.open, "the menu closes and the card stays");
}

#[test]
fn attached_images_stay_inside_the_card_and_scroll_sideways() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    shell.panels.last_mut().unwrap().images = (0..30).map(|i| PathBuf::from(format!("shot{i}.png"))).collect();
    (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
    let card = shell.panels.last().unwrap().rect;
    let shots = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("image:")).map(|a| (a.key.clone(), a.rect)).collect::<Vec<_>>();
    let seen = shots(&ui);
    assert!(seen.len() < 30 && seen.iter().all(|s| s.1.x >= card.x && s.1.x + s.1.w <= card.x + card.w), "{seen:?} in {card:?}");
    assert_eq!(seen.last().unwrap().0, "image:29", "a new image scrolls the row to its end");
    let over = seen[0].1;
    for _ in 0..60 {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(over.x + 4.0, over.y + 4.0)), 3.0);
        shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    }
    assert_eq!(shots(&ui)[0].0, "image:0", "and the wheel scrolls it back");
    for _ in 0..60 {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pan) = (Some(Vec2::new(over.x + 4.0, over.y + 4.0)), -3.0);
        shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    }
    assert_eq!(shots(&ui).last().unwrap().0, "image:29", "a sideways swipe scrolls it too");
}

#[cfg(windows)]
#[test]
fn a_web_link_in_a_message_opens_in_the_preview_and_ctrl_or_the_switch_leaves_it_to_the_browser() {
    let click = |url: &str, ctrl: bool, inside: bool| {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Text(Message { text: url.into(), ..Default::default() }));
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { links_in_preview: inside, ..Config::default() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let r = ui.access.iter().find(|a| a.key == "row:0").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 10.0, r.y + 8.0)), true);
        ui.input.mods = if ctrl { winit::keyboard::ModifiersState::CONTROL } else { Default::default() };
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let url = shell.previews.page("a").tab().url();
        (ui.link.take(), shell.previews.shows("a").then_some(url))
    };
    let (site, own) = ("https://example.com/a", "https://claude.ai/code");
    assert_eq!(click(site, false, true), (None, Some(site.into())));
    assert_eq!(click(site, true, true), (Some(site.into()), None), "Ctrl+click opens the browser");
    assert_eq!(click(site, false, false), (Some(site.into()), None), "the switch is off");
    assert_eq!(click(own, false, true), (Some(own.into()), None), "nobody signs in to claude.ai in the preview");
}

#[test]
fn running_a_shell_block_opens_a_terminal_in_the_messages_and_leaves_the_reader_where_they_were() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: std::env::temp_dir(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    let say = |store: &mut Store, text: String| store.apply("a", AgentEvent::Text(Message { user: false, text, ..Default::default() }));
    say(&mut store, "word\n\n".repeat(40));
    say(&mut store, "Try it:\n\n```sh\nnpm test\n```\n\nThen say how it went.".into());
    say(&mut store, "word\n\n".repeat(30));
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..60).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
    settle(&mut ui, &mut shell, &store);
    let find = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.starts_with(key)).map(|a| a.rect);
    for _ in 0..200 {
        if find(&ui, "run:").is_some_and(|r| r.y > 200.0) {
            break;
        }
        let row = find(&ui, "row:").unwrap();
        (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(row.x + 20.0, row.y + row.h * 0.5)), 1.0);
        settle(&mut ui, &mut shell, &store);
    }
    let run = find(&ui, "run:").expect("the block can be run");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(run.x + 5.0, run.y + 5.0)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    settle(&mut ui, &mut shell, &store);
    assert_eq!(shell.top().tab, 0, "the messages stay open");
    assert_eq!(ui.runs.len(), 1);
    assert!(find(&ui, "run-head").is_some_and(|h| h.y > run.y));
    assert!((find(&ui, "run:").unwrap().y - run.y).abs() < 1.5, "the block does not move: {} to {}", run.y, find(&ui, "run:").unwrap().y);
    say(&mut store, "more".into());
    settle(&mut ui, &mut shell, &store);
    assert!((find(&ui, "run:").unwrap().y - run.y).abs() < 1.5 && ui.runs.len() == 1, "a new message moves nothing either");
    settle(&mut ui, &mut shell, &Store::default());
    assert!(ui.runs.is_empty(), "it ends with its chat");
}

#[test]
fn a_plain_claude_chat_can_be_made_a_coordinator_from_its_menu_and_its_row() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { projects: vec![crate::config::Project { folder: "/work".into(), coordinator: "lead".into(), ..Default::default() }], ..Config::default() });
    shell.config.projects[0].add_thread("thread", "Job");
    let mut store = Store::default();
    for (id, model) in [("a", "claude-opus-5-5"), ("lead", "claude-opus-5-5"), ("thread", "claude-opus-5-5"), ("called", "claude-opus-5-5"), ("codex", "codex:gpt-6.3")] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: model.into(), mode: "auto".into() });
        store.apply(id, AgentEvent::Title(format!("Chat {id}")));
    }
    store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "Helper".into(), model: None });
    store.called.insert("called".into(), "a".into());
    let offered: Vec<&str> = store.agents.iter().filter(|a| shell.can_lead(&store, a)).map(|a| a.id.as_str()).collect();
    assert_eq!(offered, ["a", "codex"]);
    let at = Rect::new(300.0, 100.0, 1.0, 1.0);
    let run = |ui: &mut Ui, shell: &mut Shell, id: &str| {
        shell.card_menu = Some((id.into(), at, Menu { free: true, ..Menu::default() }));
        (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let r = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.contains("Make coordinator")).map(|a| a.rect).expect("the menu offers it");
        assert!(!ui.access.iter().any(|a| a.key.starts_with("menu:") && a.label.contains("Diff")), "a chat that is not open has no views to switch");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        action
    };
    assert!(matches!(run(&mut ui, &mut shell, "a"), Some(Action::Promote(id)) if id == "a"));
    assert!(run(&mut ui, &mut shell, "codex").is_none() && !shell.notice_ok && shell.notice.as_deref().is_some_and(|n| n.contains("runs on Claude")), "another provider says why");
    shell.card_menu = None;
    shell.sessions.toggle(&mut ui);
    (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let row = ui.access.iter().find(|a| a.key == "session:a").map(|a| a.rect).expect("the chat has a row");
    (ui.input.cursor, ui.input.secondary) = (Some(Vec2::new(row.x + 20.0, row.y + row.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.card_menu.as_ref().is_some_and(|m| m.0 == "a"), "a right click on a row opens the chat's menu");
}

#[test]
fn hovering_a_cut_off_chat_title_shows_all_of_it() {
    let hint = |title: &str| {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Title(title.into()));
        shell.open_aimed(&mut ui, "a".into());
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let h = shell.top().handle;
        ui.input.cursor = Some(Vec2::new(h.x + 40.0, h.y + h.h * 0.5));
        (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        ui.hint_from.is_some()
    };
    assert!(hint(&"A long title that does not fit ".repeat(8)));
    assert!(!hint("Short"));
}

#[test]
fn a_chat_that_moves_to_a_new_session_takes_only_its_own_card_along() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let aims = |shell: &Shell| shell.panels.iter().filter(|p| !p.closing).filter_map(|p| p.aim.clone()).collect::<Vec<_>>();
    shell.open_aimed(&mut ui, "worker".into());
    shell.panels.last_mut().unwrap().pinned = true;
    shell.open_aimed(&mut ui, "mine".into());
    shell.aim_at("other", "other-2");
    shell.follow(&mut ui, "other", "other-2");
    assert_eq!(aims(&shell), ["worker", "mine"], "a chat with no card leaves the open cards alone");
    shell.aim_at("worker", "worker-2");
    shell.follow(&mut ui, "worker-2", "worker-3");
    assert_eq!(aims(&shell), ["worker-3", "mine"]);
    shell.follow(&mut ui, "mine", "mine-2");
    assert_eq!(aims(&shell), ["worker-3", "mine-2"]);
}

#[test]
fn an_at_name_in_the_message_box_offers_the_subagents_and_relays_through_the_main_agent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Subagent { id: "t1".into(), title: "Echo helper".into(), model: None });
    store.apply("t1", AgentEvent::AgentId("a1".into()));
    shell.open_aimed(&mut ui, "a".into());
    let input = shell.top().input;
    frame_with(&mut ui, &mut shell, vec![Key::Text("@ech".into())], &store, true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!(shell.shown.first().map(String::as_str), Some("@Echo-helper\tworking"));
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)], &store, true);
    assert_eq!(ui.inputs[input].text(), "@Echo-helper ");
    frame_with(&mut ui, &mut shell, vec![Key::Text("hi".into())], &store, true);
    let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && crate::agents::relay::shown(&text).as_deref() == Some("to Echo helper: hi")));
}
