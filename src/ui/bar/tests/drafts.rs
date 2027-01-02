use super::*;

#[test]
fn editing_a_held_message_brings_its_chips_back() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    shell.open_aimed(&mut ui, "a".into());
    let mark = crate::marks::Mark { id: "m".into(), note: "smaller".into(), name: "#save".into(), lines: vec!["Selector: #save".into()], tab: 7, doc: 1, ..Default::default() };
    for word in ["first", "second"] {
        shell.panels.last_mut().unwrap().marks = vec![crate::marks::Mark { id: word.into(), note: word.into(), ..mark.clone() }];
        frame_with(&mut ui, &mut shell, vec![Key::Text(word.into())], &store, true);
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
    }
    assert!(shell.top().marks.is_empty() && shell.queued["a"].contains("Selector: #save"));
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Backspace)], &store, true);
    let back: Vec<(&str, u32)> = shell.top().marks.iter().map(|m| (m.id.as_str(), m.tab)).collect();
    assert_eq!((back, ui.inputs[shell.top().input].text()), (vec![("first", 7), ("second", 7)], "first\n\nsecond".into()), "chips with their pins, and no page data in the box");
}

#[test]
fn held_files_open_a_prompt_and_ctrl_p_pins_a_chat() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    shell.drag_over(&mut ui, None);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(shell.prompt_open() && ui.quads.iter().any(|q| q.extra[0] == 5.0), "held files open the prompt with a dashed drop zone");
    ui.set_input(shell.top().input, "x");
    assert_eq!(shell.drop_text(&ui, Path::new("C:\\a.png")), " C:\\a.png ", "a dropped path is not glued to the word before it");
    ui.set_input(shell.top().input, "");
    shell.drag_end(false);
    assert!(!shell.prompt_open(), "taking the files away closes it again");
    shell.drag_over(&mut ui, None);
    shell.drag_end(true);
    frame_with(&mut ui, &mut shell, vec![Key::Text("C:\\a.png ".into())], &store, true);
    assert!(shell.prompt_open() && ui.inputs[shell.top().input].text().ends_with("a.png "), "a drop keeps it open with the path");

    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+P".into())], &store, true);
    assert!(shell.top().pinned, "Ctrl+P pins the focused chat");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+P".into())], &store, true);
    assert!(!shell.top().pinned);
}

#[test]
fn pasted_image_paths_become_attachments() {
    let dir = std::env::temp_dir().join("nova thumbs test");
    std::fs::create_dir_all(&dir).unwrap();
    let shot = dir.join("shot.png");
    std::fs::write(&shot, b"").unwrap();
    let text = format!("look at \"{}\" and C:\\missing.png please", shot.display());
    let (kept, found) = take_images(&text);
    assert_eq!(kept, "look at and C:\\missing.png please");
    assert_eq!(found, [shot.clone()]);
    if let Some((drive, rest)) = shot.to_str().and_then(|s| s.split_once(":\\")).filter(|_| cfg!(windows)) {
        let wsl = format!("\"/mnt/{}/{}\"", drive.to_lowercase(), rest.replace('\\', "/"));
        assert_eq!(take_images(&wsl).1, [shot.clone()], "a WSL chat's message names the same file");
    }
    assert_eq!(attach("fix it", &found, Path::new("C:\\dev")), format!("fix it \"{}\"", shot.display()), "paths go back into the prompt when it is sent");
    let wsl = crate::remote::Remote::Wsl { distro: "Ubuntu".into() }.path("/home/u");
    let ui_images = |text: &str| Ui::new().attached(text).map_or(Vec::new(), |a| a.1.clone());
    image::RgbaImage::new(4, 4).save(&shot).unwrap();
    let other = dir.join("quoted.png");
    image::RgbaImage::new(5, 5).save(&other).unwrap();
    let blocks = |quotes: &[String], typed: &str, images: &[PathBuf]| {
        let text = quote::lead(quotes, &attach(typed, images, Path::new("C:\\dev")));
        let sent = crate::agents::attach::content(&text);
        (sent.as_array().map_or(0, |b| b.len() - 1), text)
    };
    let said = vec![format!("look at \"{}\"", other.display()), "second\n\nquote".to_string()];
    let typed = format!("and \"{}\" too", shot.display());
    for (quotes, typed, images) in [(&[][..], "> my own quote", &found[..]), (&[], "fix\n  > this", &found), (&said, "", &found), (&said, "> mine", &found), (&said, "why?", &found), (&said, typed.as_str(), &[])] {
        let (n, text) = blocks(quotes, typed, images);
        assert_eq!(n, 1, "what was attached or typed is sent, what a quote names is not: {text}");
        let shown = ui_images(&text);
        assert_eq!(shown, [shot.clone()], "the bubble shows what was sent: {text}");
        assert_eq!(quote::parts(&text).0.iter().filter(|q| q.0).count(), quotes.len() + typed.starts_with('>') as usize);
    }
    assert_eq!(blocks(&said, "no picture", &[]).0, 0);
    assert_eq!(attach("see", &[PathBuf::from("C:\\Users\\Me\\a b.png")], &wsl), "see \"/mnt/c/Users/Me/a b.png\"", "a WSL agent reads the image through /mnt");
    assert_eq!(crate::remote::seen(&crate::remote::Remote::Ssh { target: "u@h".into(), port: None }.path("/srv"), &shot), None, "an SSH machine cannot see it");
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_message_handed_back_never_replaces_what_was_typed() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let pasted = Draft { text: "typed".into(), pastes: vec!["long".into()], ..Draft::default() };
    shell.drafts.insert("a".into(), pasted);
    shell.set_draft(&mut ui, "a".into(), "sent");
    shell.set_draft(&mut ui, "b".into(), "sent");
    assert_eq!((shell.drafts["a"].text.as_str(), shell.drafts["a"].pastes.len(), shell.drafts["b"].text.as_str()), ("sent\n\ntyped", 1, "sent"));
    shell.open_aimed_with(&mut ui, "c".into(), "typed");
    shell.set_draft(&mut ui, "c".into(), "sent");
    assert_eq!(ui.inputs[shell.top().input].text(), "sent\n\ntyped");
}

#[test]
fn a_paused_chat_keeps_its_queue_until_it_is_resumed() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Status(Status::Waiting));
    shell.config.projects = vec![crate::config::Project { coordinator: "a".into(), paused: true, ..Default::default() }];
    shell.queue_once("a", "go");
    assert!(shell.next_queued(&store).is_none() && shell.has_queued("a"));
    shell.config.projects[0].paused = false;
    assert!(matches!(shell.next_queued(&store), Some(Action::Send(_, text)) if text == "go"));
}

#[test]
fn a_message_to_a_chat_that_is_still_read_waits_in_order_and_is_sent_once() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::External, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Status(Status::Done));
    shell.queue_once("a", "second");
    shell.hold("a", "first", true);
    shell.reading.insert("a".into());
    shell.hold("a", "third", false);
    assert!(shell.next_queued(&store).is_none() && shell.has_queued("a"));
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let has = |key: &str| ui.access.iter().any(|a| a.key == key);
    assert!(ui.access.iter().any(|a| a.key == "held" && a.label.starts_with("Held until this long chat is read: ")));
    assert!(has("held:Edit") && !has("held:Send now"), "nothing can be sent before the chat is read");
    shell.reading.clear();
    let mut sent = Vec::new();
    while let Some(Action::Send(_, text)) = shell.next_queued(&store) {
        sent.push(text);
    }
    assert_eq!(sent, ["first", "second\n\nthird"]);
}

#[test]
fn a_folded_paste_is_sent_whole_and_a_stashed_draft_comes_back_after_the_send() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    store.apply("a", AgentEvent::Suggest(Some("run the tests".into())));
    shell.open_aimed(&mut ui, "a".into());
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| frame_with(ui, shell, keys, &store, true);
    step(&mut ui, &mut shell, Vec::new());
    assert!(ui.access.iter().any(|a| a.key == "prompt" && a.label.starts_with("run the tests")), "the CLI's guess shows in the empty box");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)]);
    assert_eq!(ui.inputs[shell.top().input].text(), "run the tests", "Tab takes it into the box");
    ui.set_input(shell.top().input, "keep this");
    step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+S".into())]);
    step(&mut ui, &mut shell, Vec::new());
    assert!(ui.inputs[shell.top().input].text().is_empty() && ui.access.iter().any(|a| a.key == "stashed"), "the draft is put aside with a mark");
    let log: String = (1..=142).map(|i| format!("line {i}\n")).collect();
    let token = draft::fold(&mut shell.panels.last_mut().unwrap().pastes, log.trim_end());
    ui.edit_input(shell.top().input, &format!("fix {token}"));
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.access.iter().find(|a| a.key == "paste:0").map(|a| a.label.as_str()), Some("Pasted text · 142 lines"));
    let sent = step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(sent, Some(Action::Send(id, text)) if id == "a" && text == format!("fix {}", log.trim_end())), "the full paste goes in place of its chip");
    assert_eq!(ui.inputs[shell.top().input].text(), "keep this", "the stashed draft comes back after the send");
    assert!(shell.stashes.is_empty() && shell.top().pastes.is_empty());
}

#[test]
fn editing_an_earlier_message_leaves_the_drafts_quotes_alone() {
    let mut c = Chat::new();
    c.say(true, "> old quote\n\nold question");
    c.say(false, "An answer.");
    c.open();
    c.fill("my draft", &["mine"]);
    let edit = |c: &mut Chat| {
        let r = c.spot("row:0");
        c.mouse(Vec2::new(r.x + 4.0, r.y + r.h * 0.5), false, false);
        c.rest();
        c.click("edit:0");
        assert_eq!(c.shown(), has("old question", &["old quote"]), "the message's own quote is a chip again");
    };
    edit(&mut c);
    c.key(Key::Named(NamedKey::Escape));
    assert_eq!(c.shown(), has("my draft", &["mine"]));
    edit(&mut c);
    c.click("edit-cancel");
    assert_eq!(c.shown(), has("my draft", &["mine"]));
    edit(&mut c);
    c.key(Key::Named(NamedKey::Enter));
    c.key(Key::Named(NamedKey::Enter));
    assert_eq!(c.sent().unwrap(), "again > old quote\n\nold question");
    assert_eq!(c.shown(), has("my draft", &["mine"]));
}

#[test]
fn a_refused_send_keeps_the_quotes_and_a_failed_one_brings_them_back() {
    let mut c = Chat::new();
    c.store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
    c.say(false, "An answer.");
    c.open();
    c.fill("@helper please check", &["keep me"]);
    c.key(Key::Named(NamedKey::Enter));
    assert!(c.sent().is_none() && c.shell.notice.is_some());
    assert_eq!(c.shown(), has("@helper please check", &["keep me"]));
    c.store.apply("child", AgentEvent::AgentId("a1b2".into()));
    c.key(Key::Named(NamedKey::Enter));
    assert!(c.sent().unwrap().contains("> keep me"));
    assert_eq!(c.shown(), has("", &[]));
    c.fill("typed since", &["new"]);
    c.shell.set_draft(&mut c.ui, "a".into(), "> old\n\nfailed");
    assert_eq!(c.shown(), has("failed\n\n> new\n\ntyped since", &["old"]));
}

#[test]
fn a_goal_command_leaves_the_quote_in_the_box() {
    let mut c = Chat::new();
    c.say(false, "An answer.");
    c.open();
    c.fill("/goal tests pass", &["q"]);
    c.key(Key::Named(NamedKey::Enter));
    assert_eq!((c.sent().as_deref(), c.shown()), (Some("/goal tests pass"), has("", &["q"])));
    c.shell.goals.insert("a".into(), crate::goal::Goal::new("tests pass"));
    c.fill("/goal", &["q"]);
    c.key(Key::Named(NamedKey::Enter));
    assert_eq!((c.sent(), c.shown()), (None, has("/goal tests pass", &["q"])));
    c.shell.goal_back(&mut c.ui, "a", "/goal docs");
    assert_eq!(c.shown(), has("/goal docs", &["q"]));
}

#[test]
fn a_command_works_with_a_quote_in_the_box_and_leaves_it_for_the_next_message() {
    for (text, want) in [("/context", Some("/context")), ("/clear", Some("/clear")), ("/plugin:skill go", Some("/plugin:skill go")), ("!", Some("> q\n\n!")), ("/home/me is full", Some("> q\n\n/home/me is full"))] {
        let mut c = Chat::new();
        c.say(false, "An answer.");
        c.open();
        c.fill(text, &["q"]);
        c.step(vec![Key::Named(NamedKey::Enter)]);
        let sent = c.sent();
        assert_eq!(sent.as_deref(), want, "{text}");
        assert_eq!(c.shown(), if sent.unwrap().starts_with('>') { has("", &[]) } else { has("", &["q"]) }, "{text}");
    }
    let mut c = Chat::new();
    c.say(false, "An answer.");
    c.open();
    c.fill("!echo hi", &["q"]);
    c.step(vec![Key::Named(NamedKey::Enter)]);
    assert!(c.sent().is_none_or(|s| !s.contains("> q")));
    assert_eq!(c.shown(), has("", &["q"]), "a shell command leaves it too");
}

#[test]
fn held_messages_with_quotes_come_back_in_order() {
    let mut c = Chat::new();
    c.say(false, "An answer.");
    c.store.apply("a", AgentEvent::Status(Status::Working));
    c.open();
    for (quote, text) in [("q1", "first"), ("q2", "second")] {
        c.fill(text, &[quote]);
        c.key(Key::Named(NamedKey::Enter));
    }
    c.fill("third", &["q3"]);
    c.click("held:Edit");
    assert_eq!(c.shown(), has("first\n\n> q2\n\nsecond\n\n> q3\n\nthird", &["q1"]));
    c.key(Key::Named(NamedKey::Enter));
    assert_eq!(c.shell.queued["a"], "> q1\n\nfirst\n\n> q2\n\nsecond\n\n> q3\n\nthird");
    c.key(Key::Named(NamedKey::Backspace));
    assert_eq!(c.shown(), has("first\n\n> q2\n\nsecond\n\n> q3\n\nthird", &["q1"]));
}

#[test]
fn a_selection_in_the_messages_is_quoted_into_its_own_chats_box_and_sent_before_the_text() {
    let file = std::env::temp_dir().join(format!("nova-quotes-shell-{}", std::process::id())).join("drafts.json");
    _ = std::fs::remove_dir_all(file.parent().unwrap());
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    }
    for (user, text) in [(false, "First answer"), (true, "my question"), (false, "Second **bold** answer")] {
        store.apply("a", AgentEvent::Text(Message { user, text: text.into(), ..Default::default() }));
    }
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.load_drafts(Some(file.clone()));
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| frame_with(ui, shell, keys, &store, true);
    let rest = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| drop(step(ui, shell, Vec::new())));
    let mouse = |ui: &mut Ui, shell: &mut Shell, at: Vec2, pressed: bool, down: bool| {
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
        step(ui, shell, Vec::new());
        ui.input.pressed = false;
    };
    let spot = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
    let middle = |r: Rect| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
    rest(&mut ui, &mut shell);
    ui.set_input(shell.top().input, "why?");
    let (first, last) = (spot(&ui, "row:0").unwrap(), spot(&ui, "row:2").unwrap());
    mouse(&mut ui, &mut shell, Vec2::new(first.x + 1.0, first.y + 6.0), true, true);
    mouse(&mut ui, &mut shell, Vec2::new(last.x + last.w - 60.0, last.y + 6.0), false, true);
    assert!(spot(&ui, "reply").is_none(), "nothing pops up under a drag");
    mouse(&mut ui, &mut shell, Vec2::new(last.x + last.w - 60.0, last.y + 6.0), false, false);
    rest(&mut ui, &mut shell);
    let reply = spot(&ui, "reply").expect("the selection has a Reply button");
    let marked: Vec<Rect> = ui.quads.iter().filter(|q| q.color == crate::ui::MARKED).map(|q| Rect::new(q.rect[0], q.rect[1], q.rect[2], q.rect[3])).collect();
    assert!(marked.len() > 1 && !marked.iter().any(|m| m.overlaps(&reply)), "it does not cover the selection");
    mouse(&mut ui, &mut shell, middle(reply), true, true);
    mouse(&mut ui, &mut shell, middle(reply), false, false);
    rest(&mut ui, &mut shell);
    assert_eq!(shell.top().quotes, ["First answer\n\nSecond **bold** answer"], "the user's own text stays out");
    assert_eq!(ui.inputs[shell.top().input].text(), "why?");
    assert!(spot(&ui, "reply").is_none() && ui.selection.is_none() && spot(&ui, "quote:0").is_some());

    step(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Q".into())]);
    assert!(shell.notice.as_deref().is_some_and(|n| n.starts_with("Select text")));
    let row = spot(&ui, "row:0").unwrap();
    (ui.input.cursor, ui.input.pressed, ui.input.double, ui.input.down) = (Some(Vec2::new(row.x + 5.0, row.y + 6.0)), true, true, true);
    step(&mut ui, &mut shell, Vec::new());
    (ui.input.pressed, ui.input.double, ui.input.down) = (false, false, false);
    step(&mut ui, &mut shell, Vec::new());
    step(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Q".into())]);
    assert_eq!(shell.top().quotes[1..], ["First"], "the hotkey adds the next quote after the first");

    let row = spot(&ui, "row:2").unwrap();
    (ui.input.cursor, ui.input.secondary) = (Some(Vec2::new(row.x + 5.0, row.y + 6.0)), true);
    step(&mut ui, &mut shell, Vec::new());
    ui.input.secondary = false;
    rest(&mut ui, &mut shell);
    let item = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.starts_with("Reply")).map(|a| a.rect).expect("a right click offers Reply");
    assert!(item.h > 0.0);
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    rest(&mut ui, &mut shell);
    assert_eq!(shell.top().quotes[2..], ["Second **bold** answer"], "with nothing selected it quotes the message under the cursor");
    let cross = spot(&ui, "quote:2:remove").unwrap();
    mouse(&mut ui, &mut shell, middle(cross), true, true);
    mouse(&mut ui, &mut shell, middle(cross), false, false);
    assert_eq!(shell.top().quotes.len(), 2);

    ui.set_input(shell.top().input, "");
    shell.open_aimed(&mut ui, "b".into());
    shell.panels.last_mut().unwrap().expanded = true;
    rest(&mut ui, &mut shell);
    assert!(shell.top().quotes.is_empty(), "another chat gets no quote");
    shell.save_drafts(&ui);
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.load_drafts(Some(file.clone()));
    shell.open_aimed(&mut ui, "a".into());
    shell.panels.last_mut().unwrap().expanded = true;
    rest(&mut ui, &mut shell);
    assert_eq!(shell.top().quotes.len(), 2, "quotes come back after a restart, with no text typed");
    ui.set_input(shell.top().input, "why?");
    let sent = step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
    assert!(matches!(sent, Some(Action::Send(id, text)) if id == "a" && text == "> First answer\n>\n> Second **bold** answer\n\n> First\n\nwhy?"));
    assert!(shell.top().quotes.is_empty());
    shell.save_drafts(&ui);
    assert!(draft::read(&file).is_empty(), "sent quotes are gone from the drafts");
    _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn unsent_text_survives_a_restart_for_its_own_chat_only() {
    let file = std::env::temp_dir().join(format!("nova-drafts-shell-{}", std::process::id())).join("drafts.json");
    _ = std::fs::remove_dir_all(file.parent().unwrap());
    let mut store = Store::default();
    for id in ["a", "b"] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
    }
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.load_drafts(Some(file.clone()));
    shell.open_aimed(&mut ui, "a".into());
    ui.set_input(shell.top().input, "half a thought");
    (0..80).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(shell.drafts_job.take().is_some_and(|j| j.join().is_ok()), "the debounced write ran off the frame");
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.load_drafts(Some(file.clone()));
    shell.open_aimed(&mut ui, "b".into());
    assert_eq!(ui.inputs[shell.top().input].text(), "", "another chat gets nothing");
    shell.open_aimed(&mut ui, "a".into());
    assert_eq!(ui.inputs[shell.top().input].text(), "half a thought");
    ui.set_input(shell.top().input, "");
    shell.save_drafts(&ui);
    assert!(draft::read(&file).is_empty(), "text that was sent or emptied is not brought back");
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.load_drafts(Some(file.clone()));
    shell.open_aimed(&mut ui, "a".into());
    assert_eq!(ui.inputs[shell.top().input].text(), "");
    _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn a_chat_closed_while_dictating_keeps_its_words_and_leaves_the_next_chat_alone() {
    use crate::voice::{Dictation, Heard};
    for listening in [true, false] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        }
        shell.open_aimed(&mut ui, "a".into());
        let step = |ui: &mut Ui, shell: &mut Shell| drop(frame_with(ui, shell, Vec::new(), &store, true));
        step(&mut ui, &mut shell);
        ui.reduced = true;
        let (tx, d) = Dictation::fake();
        let input = shell.top().input;
        shell.dictation = Some((input, d));
        tx.send(Heard::Partial("some words".into())).unwrap();
        step(&mut ui, &mut shell);
        assert_eq!(ui.inputs[input].text(), "some words");
        if !listening {
            shell.stop_dictation();
        }
        shell.spare.push(input);
        shell.panels.clear();
        shell.open_aimed(&mut ui, "b".into());
        assert_eq!(shell.top().input, input, "the next chat takes over the text field");
        _ = tx.send(Heard::Text("some words more".into()));
        step(&mut ui, &mut shell);
        step(&mut ui, &mut shell);
        assert_eq!(ui.inputs[input].text(), "", "nothing is typed into the other chat");
    }
}

#[test]
fn dictated_text_lands_at_the_caret_and_esc_stops_listening_without_closing_the_chat() {
    use crate::voice::{Dictation, Heard};
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| frame_with(ui, shell, keys, &store, true);
    step(&mut ui, &mut shell, Vec::new());
    ui.set_input(shell.top().input, "fix the parser");
    ui.reduced = true;
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowLeft); 6]);
    assert_eq!(ui.access.iter().find(|a| a.key == "dictate").and_then(|a| a.value.as_deref()), Some("listening"));
    tx.send(Heard::Partial("token".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.inputs[shell.top().input].text(), "fix the token parser", "words show while they are spoken");
    tx.send(Heard::Partial("tokenizer".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer parser");
    tx.send(Heard::Text("tokenizer and".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer and parser", "the finished phrase replaces the live words, spaced like typing");
    tx.send(Heard::Partial("then".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    tx.send(Heard::Text(String::new())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer and parser", "live words that came to nothing go away");
    step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
    assert!(shell.dictation.is_none() && shell.prompt_open(), "Esc stops listening and leaves the chat open");
    drop(tx);
    step(&mut ui, &mut shell, Vec::new());
    assert!(shell.ending.is_empty());
    ui.set_input(shell.top().input, "");
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    tx.send(Heard::Partial("run the".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    step(&mut ui, &mut shell, vec![Key::Shortcut("Alt+V".into())]);
    assert!(shell.dictation.is_none(), "the hotkey stops it too");
    tx.send(Heard::Text("run the tests".into())).unwrap();
    drop(tx);
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!((ui.inputs[shell.top().input].text().as_str(), shell.ending.len()), ("run the tests", 0), "words still being heard when it stops are kept");
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    tx.send(Heard::Partial("cut off".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    shell.stop_dictation();
    drop(tx);
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!(ui.inputs[shell.top().input].text(), "run the tests cut off", "live words stay if the last phrase never arrives");
    ui.set_input(shell.top().input, "");
    ui.reduced = false;
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    tx.send(Heard::Partial("hello world".into())).unwrap();
    for _ in 0..8 {
        step(&mut ui, &mut shell, Vec::new());
    }
    let typed = ui.inputs[shell.top().input].text();
    assert!(!typed.is_empty() && "hello world".starts_with(&typed) && typed.len() < 11, "heard words type out: {typed:?}");
    tx.send(Heard::Text("hello world.".into())).unwrap();
    for _ in 0..40 {
        step(&mut ui, &mut shell, Vec::new());
    }
    assert_eq!(ui.inputs[shell.top().input].text(), "hello world.");
    ui.set_input(shell.top().input, "");
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    tx.send(Heard::Failed("No microphone".into())).unwrap();
    step(&mut ui, &mut shell, Vec::new());
    assert_eq!((shell.dictation.is_none(), shell.notice.as_deref()), (true, Some("No microphone")));
}

#[test]
fn voice_chat_sends_what_was_said_reads_the_reply_and_listens_again() {
    use crate::voice::{Dictation, Heard};
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let (tx, d) = Dictation::fake();
    (shell.dictation, shell.talk) = (Some((shell.top().input, d)), Some(Talk::Listening(None)));
    tx.send(Heard::Text("run the tests".into())).unwrap();
    let sent = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(matches!(sent, Some(Action::Send(ref id, ref text)) if id == "a" && text == "run the tests"), "a pause sends what was said");
    assert!(matches!(shell.talk, Some(Talk::Thinking(false))));
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    store.apply("a", AgentEvent::Text(Message { user: true, text: "run the tests".into(), ..Default::default() }));
    store.apply("a", AgentEvent::Text(Message { text: "All **42** pass:\n\n```\ncargo test\n```".into(), ..Default::default() }));
    store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert!(matches!(shell.talk, Some(Talk::Speaking(_))));
    assert_eq!(reply(store.get("a").unwrap()), "All 42 pass:");
    while matches!(shell.talk, Some(Talk::Speaking(_))) {
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    }
    assert!(matches!(shell.talk, Some(Talk::Listening(Some(_)))), "listens again after the reply");
    tx.send(Heard::Text("All 42 pass.".into())).unwrap();
    assert!(frame_with(&mut ui, &mut shell, Vec::new(), &store, true).is_none(), "the end of the reply, heard from the speakers, is not sent");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    assert!(shell.talk.is_none() && shell.dictation.is_none() && shell.prompt_open(), "Esc ends voice chat and keeps the chat open");
    frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+V".into())], &store, true);
    assert!(matches!(shell.talk, Some(Talk::Listening(_))) || shell.notice.as_deref().is_some_and(|n| n.contains("no speech model") || cfg!(unix)), "its hotkey starts it, and tests download no model");
}

#[test]
fn speaking_during_voice_chat_cuts_the_reading_short_steers_the_turn_or_stops_it() {
    use crate::voice::{Dictation, Heard, Speech};
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    let (tx, d) = Dictation::fake();
    shell.dictation = Some((shell.top().input, d));
    let reading = || Some(Talk::Speaking(Speech::say("The tests pass and the server is up.".into(), Default::default())));
    let mut hear = |shell: &mut Shell, store: &Store, heard: Heard| {
        tx.send(heard).unwrap();
        frame_with(&mut ui, shell, Vec::new(), store, true)
    };
    shell.talk = reading();
    assert!(hear(&mut shell, &store, Heard::Partial("no wait".into())).is_none() && matches!(shell.talk, Some(Talk::Listening(Some(_)))), "the first words stop the reading");
    assert!(matches!(hear(&mut shell, &store, Heard::Text("no wait, restart it".into())), Some(Action::Send(_, t)) if t == "no wait, restart it"), "and the whole phrase is sent");
    shell.talk = reading();
    hear(&mut shell, &store, Heard::Partial("stop".into()));
    assert!(hear(&mut shell, &store, Heard::Text("Stop.".into())).is_none() && matches!(shell.talk, Some(Talk::Listening(_))), "stop only ends the reading");
    store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
    shell.talk = Some(Talk::Thinking(true));
    assert!(hear(&mut shell, &store, Heard::Text("Um.".into())).is_none() && matches!(shell.talk, Some(Talk::Thinking(true))));
    assert!(matches!(hear(&mut shell, &store, Heard::Text("use the other port".into())), Some(Action::Send(_, t)) if t == "use the other port"), "words during a turn steer it");
    assert!(matches!(hear(&mut shell, &store, Heard::Text("Stop".into())), Some(Action::Stop(id)) if id == "a") && matches!(shell.talk, Some(Talk::Listening(None))), "stop during a turn stops it");
}

#[test]
fn a_draft_in_a_chat_that_never_started_is_kept_for_the_next_run_as_a_new_prompt() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let launch = crate::agents::driver::Launch { folder: "/work".into(), model: None, effort: None, mode: None, resume: None, fork: false, args: Vec::new(), env: Vec::new(), modes: Default::default(), standards: String::new(), login: String::new() };
    shell.unborn.insert("a".into(), crate::Unborn { launch, token: None, lead: None });
    shell.set_draft(&mut ui, "a".into(), "prompt A");
    shell.set_draft(&mut ui, String::new(), "half of prompt B");
    shell.set_draft(&mut ui, "b".into(), "other");
    let mut kept: Vec<(String, String)> = shell.drafts_now(&ui).into_iter().map(|(id, d)| (id, d.text)).collect();
    kept.sort();
    assert_eq!(kept, [(String::new(), "half of prompt B\n\nprompt A".to_string()), ("b".into(), "other".into())]);
    assert_eq!(shell.drafts["a"].text, "prompt A", "each stays in its own box while Nova runs");
    assert!(shell.has_draft(&ui, "a") && !shell.has_draft(&ui, "c"));
}

#[test]
fn a_draft_follows_its_chat_back_and_joins_what_is_there() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.set_draft(&mut ui, "fork".into(), "half typed");
    shell.hand_draft(&mut ui, "fork", "fork");
    assert_eq!(shell.drafts["fork"].text, "half typed");
    shell.hand_draft(&mut ui, "fork", "old");
    assert!(!shell.drafts.contains_key("fork") && shell.drafts["old"].text == "half typed");
    shell.open_aimed_with(&mut ui, "old".into(), "there");
    shell.drafts.insert("fork".into(), Draft { text: "more".into(), images: vec!["a.png".into()], ..Draft::default() });
    shell.hand_draft(&mut ui, "fork", "old");
    let p = shell.top();
    assert_eq!((ui.inputs[p.input].text().as_str(), p.images.len()), ("there\n\nmore", 1));
}

#[test]
fn a_waiting_message_is_kept_as_a_draft_but_a_schedule_that_waits_is_not() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.config.schedules = vec![crate::schedule::Schedule { when: crate::schedule::When::Every(1800), prompt: "run the tests".into(), folder: None, model: String::new(), effort: String::new(), mode: String::new(), next: u64::MAX, chat: Some("a".into()), title: String::new(), failed: None, waiting: Some(1), queued: true, stall: None, news: String::new() }];
    shell.queued.insert("a".into(), "run the tests".into());
    shell.queued.insert("b".into(), "typed by hand".into());
    let kept: Vec<(String, String)> = shell.drafts_now(&ui).into_iter().map(|(id, d)| (id, d.text)).collect();
    assert_eq!(kept, [("b".to_string(), "typed by hand".to_string())]);
}

#[test]
fn a_goal_that_never_started_comes_back_alone_and_the_draft_waits() {
    for open in [true, false] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        if open {
            shell.open_aimed(&mut ui, "a".into());
        }
        shell.set_draft(&mut ui, "a".into(), "half a thought");
        shell.goal_back(&mut ui, "a", "/goal tests pass");
        shell.goal_back(&mut ui, "a", "/goal tests pass");
        shell.open_aimed(&mut ui, "a".into());
        assert_eq!((ui.inputs[shell.top().input].text().as_str(), shell.stashes["a"].text.as_str()), ("/goal tests pass", "half a thought"), "{open}");
    }
}

#[test]
fn a_second_click_on_the_goal_pencil_keeps_the_edit() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.goals.insert("a".into(), crate::goal::Goal::new("tests pass"));
    shell.open_aimed(&mut ui, "a".into());
    let mut p = shell.panels.pop().unwrap();
    ui.set_input(p.input, "my draft");
    shell.edit_goal(&mut ui, &mut p, "a");
    assert_eq!(ui.inputs[p.input].text(), "/goal tests pass");
    ui.set_input(p.input, "/goal tests pass and lint is clean");
    shell.edit_goal(&mut ui, &mut p, "a");
    assert_eq!((ui.inputs[p.input].text().as_str(), shell.stashes["a"].text.as_str()), ("/goal tests pass and lint is clean", "my draft"));
}

#[test]
fn the_goal_pencil_puts_a_pasted_text_aside_with_the_draft() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    shell.goals.insert("a".into(), crate::goal::Goal::new("tests pass"));
    shell.open_aimed(&mut ui, "a".into());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
    let paste = "line\n".repeat(60);
    let input = shell.top().input;
    let token = draft::fold(&mut shell.panels.last_mut().unwrap().pastes, &paste);
    ui.set_input(input, &token);
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let r = ui.access.iter().find(|a| a.key == "goal-edit:a").map(|a| a.rect).expect("the pencil");
    (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
    frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
    assert_eq!((ui.inputs[input].text().as_str(), shell.stashes["a"].pastes.len()), ("/goal tests pass", 1));
}

#[test]
fn the_send_button_does_what_enter_does_in_every_message_box() {
    for layout in ["orbit", "console"] {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
        let run = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| (0..40).map(|i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, store, true)).fold(None, Option::or);
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store| {
            let r = ui.access.iter().find(|a| a.key == "send").expect("the box has a send button").rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            run(ui, shell, store, Vec::new())
        };
        let state = |ui: &Ui| ui.access.iter().find(|a| a.key == "send").map(|a| (a.label.clone(), a.value.is_some()));
        shell.open_aimed(&mut ui, "a".into());
        run(&mut ui, &mut shell, &store, vec![Key::Text("x".into())]);
        run(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Backspace)]);
        assert_eq!(state(&ui), Some(("Send (Enter)".into(), true)), "{layout}: nothing to send yet");
        assert!(press(&mut ui, &mut shell, &store).is_none() && shell.prompt_open(), "{layout}: so a click does nothing");
        run(&mut ui, &mut shell, &store, vec![Key::Text("fix it".into())]);
        assert!(matches!(press(&mut ui, &mut shell, &store), Some(Action::Send(id, text)) if id == "a" && text == "fix it"), "{layout}");
        assert!(ui.inputs[shell.top().input].text().is_empty() && shell.open, "{layout}: the box is empty and keeps the focus");
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        run(&mut ui, &mut shell, &store, vec![Key::Text("then this".into())]);
        assert!(state(&ui).unwrap().0.starts_with("Send when this turn ends"), "{layout}");
        assert!(press(&mut ui, &mut shell, &store).is_none() && shell.has_queued("a"), "{layout}: a busy chat holds it, as Enter does");
        shell.open_prompt(&mut ui, "");
        run(&mut ui, &mut shell, &store, vec![Key::Text("a new one".into())]);
        assert!(matches!(press(&mut ui, &mut shell, &store), Some(Action::Launch(text)) if text == "a new one"), "{layout}");
    }
}

#[test]
fn a_draft_shows_once_as_a_card_that_edits_in_place_and_inserts_the_edited_text() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
    let draft = || AgentEvent::Text(crate::agents::Message { text: "Nice work".into(), draft: true, ..Default::default() });
    store.apply("a", draft());
    store.apply("a", draft());
    assert_eq!(store.get("a").unwrap().messages.len(), 1, "the tool call and the transcript name the same draft");
    shell.open_aimed(&mut ui, "a".into());
    (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w - 2.0, r.y + r.h - 2.0)), true);
        frame_with(ui, shell, Vec::new(), &store, true);
        ui.input.pressed = false;
    };
    press(&mut ui, &mut shell, "draft-text:0");
    frame_with(&mut ui, &mut shell, vec![Key::Text(", Ada".into()), Key::Named(NamedKey::Enter), Key::Text("Joe".into())], &store, true);
    assert!(ui.inputs[shell.top().input].text().is_empty() && ui.drafting(), "the message box stays empty");
    frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
    assert!(!ui.drafting() && !shell.top().closing, "Escape only ends the edit");
    frame_with(&mut ui, &mut shell, vec![Key::Text("hi".into())], &store, true);
    assert_eq!(ui.inputs[shell.top().input].text(), "hi", "then typing goes to the message box again");
    #[cfg(windows)]
    {
        let page = shell.previews.page("a");
        page.open = true;
        page.tab().state.borrow_mut().url = "http://localhost:1/".into();
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, "draft-insert:0");
        assert_eq!(shell.previews.page("a").tab().queued_text(), Some("Nice work, Ada\nJoe".into()));
    }
}

#[test]
fn an_unsent_draft_comes_back_when_its_chat_reopens() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let mut store = Store::default();
    store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
    shell.open_aimed(&mut ui, "a".into());
    frame_with(&mut ui, &mut shell, vec![Key::Text("half a thought".into())], &store, true);
    shell.dismiss();
    (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
    assert!(shell.panels.is_empty());
    shell.open_aimed(&mut ui, "a".into());
    assert_eq!(ui.inputs[shell.top().input].text(), "half a thought");
}

#[test]
fn an_unsent_new_prompt_survives_another_card_and_goes_once_it_is_sent() {
    let mut ui = Ui::new();
    let mut shell = Shell::new(&mut ui, Config::default());
    let wait = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| drop(frame(ui, shell, Vec::new())));
    let typed = |ui: &Ui, shell: &Shell| ui.inputs[shell.top().input].text();
    shell.open_prompt(&mut ui, "");
    frame(&mut ui, &mut shell, vec![Key::Text("half a plan".into())]);
    shell.toggle_settings(&mut ui);
    wait(&mut ui, &mut shell);
    assert_eq!(shell.panels.len(), 1, "only Settings is left");
    shell.open_prompt(&mut ui, "!");
    assert_eq!(typed(&ui, &shell), "half a plan!", "typing in the scene goes on with the draft");
    shell.dismiss();
    shell.open_prompt(&mut ui, "");
    assert_eq!((typed(&ui, &shell), shell.panels.iter().filter(|p| p.fresh()).count()), ("half a plan!".into(), 1), "also while the box is still fading");
    shell.dismiss();
    wait(&mut ui, &mut shell);
    shell.open_prompt(&mut ui, "/");
    assert_eq!((typed(&ui, &shell), shell.stashes[""].text.as_str()), ("/".into(), "half a plan!"), "a command puts the draft aside");
    shell.stashes.clear();
    ui.set_input(shell.top().input, "build it");
    assert!((0..3).any(|i| matches!(frame(&mut ui, &mut shell, if i == 0 { vec![Key::Named(NamedKey::Enter)] } else { Vec::new() }), Some(Action::Launch(p)) if p == "build it")));
    wait(&mut ui, &mut shell);
    shell.open_prompt(&mut ui, "");
    assert_eq!(typed(&ui, &shell), "", "a sent prompt does not come back");
}
