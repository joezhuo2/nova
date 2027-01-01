use super::*;

const NAMES: [&str; 22] = [
    "Zebrine Shop", "zebrine-shop", "axolotl-tools", "Quokka ledger rework", "Walrus thread", "Marmoset questions", "gibbon-lab", "Narwhal probe notes", "pangolin box", "pemberton@pangolin.lan", "heron", "Heron-24.04",
    "wombat-team", "ocelot-news", "My Ibex Files", "lemur-lane", "okapi-org", "tapir-web", "Cache the vicuna pages", "numbat-dev", "dingo", "Bongo drum",
];
const ODD: [&str; 22] = [
    "Project 5 layoffs", "2027", "Chat 2 with Dr Smith", "192.168.4.20", "\u{1F389}", "X", "Memory", "Auto", "agents", "qqword", "Projects", "High",
    "Chat 3", "7", "Folder 1", "\u{4F60}", "Server", "tokens", "42", "Settings", "Opus", "10.0.0.7",
];

fn private_shell(ui: &mut Ui, layout: &str, mode: &str, names: [&str; 22], talk: &str) -> (Shell, Store) {
    let [project, shop, tools, ledger, walrus, marmoset, lab, probe, server, host, wsl, distro, _, news, extra, lane, owner, repo, pull, _, code, late] = names;
    let at = |root: &str, name: &str| PathBuf::from(format!("{root}/{name}"));
    let project = crate::config::Project { name: project.into(), folder: at("/work", shop), folders: vec![at("/work", tools)], design_file: format!("{code}/DESIGN.md"), threads: vec![crate::config::Thread { id: "b".into(), title: walrus.into(), resolved: false }], ..Default::default() };
    let plan = |folder: &str, chat: Option<&str>, title: &str, failed: Option<String>| crate::schedule::Schedule { when: crate::schedule::When::Daily(540), prompt: "Say hello".into(), folder: Some(at("/work", folder)), model: String::new(), effort: String::new(), mode: String::new(), next: 9, chat: chat.map(Into::into), title: title.into(), failed, waiting: None, queued: false, stall: None };
    let there = |name: &str, remote| crate::remote::Host { name: name.into(), remote, folder: "~".into(), password: false };
    let config = Config {
        layout: layout.into(),
        privacy: mode.into(),
        folder: Some(at("/home/pemberton", shop)),
        recent: vec![at("/home/pemberton", tools)],
        add_dirs: vec![at("/home/pemberton", extra)],
        projects: vec![project],
        schedules: vec![plan(news, None, "", None), plan(news, Some("b"), walrus, Some(format!("Its folder {news} is gone")))],
        remotes: vec![there(server, crate::remote::Remote::Ssh { target: host.into(), port: None }), there(wsl, crate::remote::Remote::Wsl { distro: distro.into() })],
        ..Config::default()
    };
    let mut shell = Shell::new(ui, config);
    let slug = format!("{owner}/{repo}");
    crate::pulls::lock(&shell.code.pulls).rows = vec![crate::pulls::Row { repo: slug.clone(), number: 3, title: pull.into(), chat: "a".into(), chat_title: ledger.into(), home: at("/work", shop), ..Default::default() }];
    worktrees_card::lock(&shell.code.trees).list = vec![git::Tree { root: at("/work", shop), path: at(&format!("/work/{shop}/.claude/worktrees"), lane), branch: format!("worktree-{lane}"), at: 5, changed: Some(2), locked: false, lock: String::new(), gone: false }];
    {
        let mut s = crate::setup::lock(&shell.setup);
        (s.signed_in, s.account, s.plan) = (true, Some("pemberton@capybara.io".into()), Some("max".into()));
    }
    let mut store = Store::default();
    for (id, title, root, home) in [("a", ledger, "/work", shop), ("b", walrus, "/work", tools), ("c", marmoset, "/tmp", lab), ("d", late, "/tmp", lab)] {
        store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: at(root, home), model: "claude-opus-5-6".into(), mode: "auto".into() });
        store.apply(id, AgentEvent::Title(title.into()));
    }
    store.apply("a", AgentEvent::Subagent { id: "kid".into(), title: probe.into(), model: None });
    store.apply("d", AgentEvent::Failed("Could not start the agent".into()));
    store.apply("d", AgentEvent::Status(crate::agents::Status::Error));
    store.agents.iter_mut().find(|a| a.id == "d").unwrap().unsent = Some(vec![("2".into(), format!("Waiting: {talk}"))]);
    shell.set_draft(ui, "d".into(), &format!("Half typed: {talk}"));
    shell.goals.insert("a".into(), crate::goal::Goal::new(&format!("Finish {talk}")));
    let a = store.agents.iter_mut().find(|a| a.id == "a").unwrap();
    a.messages.push_back(Message { user: true, text: "Look at the weasel in /home/pemberton/x, mail pemberton@capybara.io".into(), ..Default::default() });
    (shell, store)
}

const TALK: &str = "Quokka ledger rework for zebrine-shop";
const PRIVATE: [&str; 25] = [
    "pangolin", "quokka", "ledger", "walrus", "narwhal", "marmoset", "zebrine", "axolotl", "ocelot", "gibbon", "lemur", "ibex", "pemberton", "wombat", "capybara", "okapi", "tapir", "claude max", "probe notes", "heron", "vicuna", "numbat", "dingo", "bongo", "drum",
];

fn said(ui: &Ui) -> Vec<String> {
    let spoken = ui.access.iter().flat_map(|a| std::iter::once(a.label.clone()).chain(a.value.clone()));
    ui.drawn().into_iter().chain(spoken).collect()
}

fn leaks(all: Vec<String>) -> Vec<String> {
    all.into_iter().filter(|t| PRIVATE.iter().any(|p| t.to_lowercase().contains(p))).collect()
}

fn private_views(layout: &str, mode: &str, names: [&str; 22], talk: &str) -> Vec<(String, Vec<String>)> {
    let mut ui = Ui::new();
    let (mut shell, store) = private_shell(&mut ui, layout, mode, names, talk);
    let mut found = Vec::new();
    fn draw(ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>) {
        ui.begin(Vec2::new(1400.0, 1000.0), 1.0, 0.1);
        ui.input.keys = keys;
        let tips = store.agents.iter().map(|a| Tip { id: &a.id, pos: Vec2::new(700.0, 300.0), depth: 0.0, fade: 1.0, title: &a.title, mode: "", status: a.status, selected: a.id == "a", sub: a.parent.is_some(), hover: a.id == "a", folder: &a.home }).collect();
        let view = View { store, now: 0, hover: Some(("a", Vec2::new(700.0, 300.0))), live: &|_| true, tips, folders: Vec::new(), maximized: false, nucleus: None };
        shell.build(ui, view);
        ui.end();
    }
    let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
        let r = ui.access.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("{key} is not on screen")).rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        draw(ui, shell, &store, Vec::new());
        (ui.input.cursor, ui.input.pressed) = (None, false);
    };
    let mut look = |name: &str, ui: &mut Ui, shell: &mut Shell| {
        (0..13).for_each(|_| draw(ui, shell, &store, Vec::new()));
        found.push((name.to_string(), said(ui)));
    };
    look("start", &mut ui, &mut shell);
    if let Some(r) = ui.access.iter().find(|a| a.key == "subagents-more:a").map(|a| a.rect) {
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        look("subagents", &mut ui, &mut shell);
        ui.input.cursor = None;
    }
    shell.sessions.toggle(&mut ui);
    look("sessions", &mut ui, &mut shell);
    for tab in GROUPS.iter().flat_map(|g| g.tabs).map(|t| t.0).chain(["dashboard"]) {
        shell.more_run(&mut ui, tab, None);
        look(tab, &mut ui, &mut shell);
        let row = ui.access.iter().find(|a| a.rect.w > 100.0 && ["schedule:", "pull:", "tree:", "project:"].iter().any(|k| a.key.starts_with(k))).map(|a| a.rect);
        if let Some(r) = row {
            ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.3, r.y + r.h * 0.3));
            look(&format!("{tab} row"), &mut ui, &mut shell);
            ui.input.cursor = None;
        }
        shell.more_run(&mut ui, tab, None);
    }
    shell.toggle_settings(&mut ui);
    for tab in 0..SETTINGS_TABS.len() {
        shell.settings_tab = tab;
        look("settings", &mut ui, &mut shell);
        if !shell.accounts.1.iter().any(|a| a.name == names[12]) {
            shell.accounts.1.push(crate::accounts::Account { name: names[12].into(), kind: "Subscription".into() });
        }
        look(SETTINGS_TABS[tab], &mut ui, &mut shell);
    }
    shell.toggle_settings(&mut ui);
    shell.want_remotes = true;
    look("remotes", &mut ui, &mut shell);
    shell.open_aimed(&mut ui, "a".into());
    for tab in 0..6 {
        shell.panels.last_mut().unwrap().tab = tab;
        look(&format!("chat {tab}"), &mut ui, &mut shell);
    }
    {
        let p = shell.panels.last_mut().unwrap();
        (p.tab, p.quotes) = (0, vec![format!("Quoted: {talk}")]);
        p.marks = vec![crate::marks::Mark { id: "m".into(), note: format!("Noted: {talk}"), name: "Save".into(), lines: Vec::new(), source: None, picture: None, tab: 0, doc: 0 }];
    }
    look("chips", &mut ui, &mut shell);
    for i in 0..ui.access.len() {
        let r = ui.access[i].rect;
        if ["quote:", "mark:", "goal"].iter().any(|k| ui.access[i].key.starts_with(k)) {
            ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.3, r.y + r.h * 0.5));
            look("chip tooltip", &mut ui, &mut shell);
        }
    }
    ui.input.cursor = None;
    shell.panels.last_mut().unwrap().quotes.clear();
    shell.panels.last_mut().unwrap().marks.clear();
    shell.set_draft(&mut ui, "a".into(), "@");
    look("at menu", &mut ui, &mut shell);
    let row = ui.access.iter().find(|a| a.key.starts_with("menu:0:")).expect("the @ menu shows the subagent").key.clone();
    press(&mut ui, &mut shell, &row);
    look("at picked", &mut ui, &mut shell);
    shell.open_aimed(&mut ui, "d".into());
    look("failed chat", &mut ui, &mut shell);
    let slug = format!("{}/{}", names[16], names[17]);
    shell.repos.demo = Some(Default::default());
    shell.open_pull(&mut ui, &slug, 3, PathBuf::from("/work").join(names[1]));
    shell.repos.demo = None;
    look("review", &mut ui, &mut shell);
    {
        let mut hub = crate::review::lock(&shell.code.review.hub);
        let mut p = crate::review::Pull::clone(hub.pull.as_ref().unwrap());
        (p.title, p.author, p.head, p.base) = (names[18].into(), names[19].into(), format!("{}-next", names[15]), names[15].into());
        p.files.iter_mut().for_each(|f| f.path = format!("{}/{}", names[20], f.path.rsplit('/').next().unwrap()));
        p.threads.iter_mut().for_each(|t| t.path = format!("{}/limits.rs", names[20]));
        p.threads.iter_mut().flat_map(|t| &mut t.said).chain(p.reviews.iter_mut().map(|r| &mut r.1)).for_each(|s| s.author = names[19].into());
        hub.pull = Some(p.into());
    }
    look("review", &mut ui, &mut shell);
    let files: Vec<Rect> = ui.access.iter().filter(|a| a.key.starts_with("review-file:")).map(|a| a.rect).collect();
    for r in files {
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        look("review file", &mut ui, &mut shell);
    }
    ui.input.cursor = None;
    shell.code.issue.form = Some(crate::issue::Form { repo: slug.clone(), title: "A cache".into(), ..Default::default() });
    shell.open_issue(&mut ui, "", Some(PathBuf::from("/work").join(names[1])));
    crate::issue::lock(&shell.code.issue.hub).places = vec![crate::issue::Place { repo: slug.clone(), folder: PathBuf::from("/work").join(names[1]) }];
    look("issue", &mut ui, &mut shell);
    {
        let facts = crate::issue::Facts { repo: slug.clone(), sorts: true, labels: vec![("bug".into(), String::new()), (names[20].into(), format!("Owned by {talk}"))], people: vec![names[19].into()], milestones: vec![(3, names[21].into())], ..Default::default() };
        crate::issue::lock(&shell.code.issue.hub).facts = Some(facts.into());
    }
    for (key, item) in [("issue-labels", 1), ("issue-people", 0), ("issue-milestone", 1)] {
        press(&mut ui, &mut shell, key);
        look(key, &mut ui, &mut shell);
        let row = ui.access.iter().find(|a| a.key.starts_with(&format!("menu:{item}:"))).unwrap_or_else(|| panic!("{key} shows no row {item}")).key.clone();
        press(&mut ui, &mut shell, &row);
        look(&format!("{key} picked"), &mut ui, &mut shell);
        draw(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Escape)]);
        look("issue picks", &mut ui, &mut shell);
    }
    {
        let mut hub = crate::issue::lock(&shell.code.issue.hub);
        (hub.sent, hub.news) = (crate::issue::Sent::Failed("No answer".into()), true);
    }
    look("issue failed", &mut ui, &mut shell);
    shell.toggle_projects(&mut ui);
    shell.panels.last_mut().unwrap().folder = Some(PathBuf::from("/work").join(names[1]));
    look("project", &mut ui, &mut shell);
    for tab in ["Instructions", "Pinned files", "Memory", "Settings", "Design", "Threads"] {
        press(&mut ui, &mut shell, &format!("project-tab:{tab}"));
        look(tab, &mut ui, &mut shell);
    }
    shell.panels.last_mut().unwrap().folder = None;
    look("projects", &mut ui, &mut shell);
    for _ in 0..2 {
        press(&mut ui, &mut shell, "project:0-remove");
        look("removing", &mut ui, &mut shell);
    }
    shell.notice = Some(format!("Deleted {talk}"));
    look("notice", &mut ui, &mut shell);
    shell.open_palette(&mut ui);
    look("palette", &mut ui, &mut shell);
    for i in 0..ui.access.len() {
        let r = ui.access[i].rect;
        if r.w > 0.0 {
            ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
            (0..12).for_each(|_| draw(&mut ui, &mut shell, &store, Vec::new()));
            found.push(("tooltip".into(), said(&ui)));
        }
        if i > 40 {
            break;
        }
    }
    found
}

#[test]
fn no_private_name_reaches_the_screen_or_the_accessibility_tree() {
    let _one = crate::remote::ASKING.lock().unwrap_or_else(|e| e.into_inner());
    let views = [("orbit", privacy::ALWAYS), ("console", privacy::ALWAYS), ("console", "off")];
    let [orbit, console, open] = std::thread::scope(|s| views.map(|(layout, mode)| s.spawn(move || private_views(layout, mode, NAMES, TALK))).map(|t| t.join().unwrap()));
    for (layout, views) in [("orbit", orbit), ("console", console)] {
        let bad: Vec<_> = views.into_iter().map(|v| (v.0, leaks(v.1))).filter(|v| !v.1.is_empty()).collect();
        let mut said: Vec<_> = bad.iter().flat_map(|(view, texts)| texts.iter().map(move |t| (t, view))).collect();
        said.sort();
        said.dedup_by_key(|s| s.0);
        assert!(said.is_empty(), "{layout}: {said:#?}");
    }
    let open: Vec<_> = open.into_iter().map(|v| (v.0, leaks(v.1))).collect();
    let seen = |word: &str| open.iter().any(|v| v.1.iter().any(|t| t.to_lowercase().contains(word)));
    let unseen: Vec<_> = PRIVATE.iter().filter(|p| !seen(p)).collect();
    assert!(unseen.is_empty(), "the views never draw {unseen:?}, so the test proves nothing about them");
}

#[test]
fn the_palette_finds_a_chat_by_its_real_name_and_shows_its_stand_in() {
    let mut ui = Ui::new();
    let (mut shell, store) = private_shell(&mut ui, "console", privacy::ALWAYS, NAMES, TALK);
    shell.open_palette(&mut ui);
    for keys in [vec![], vec![Key::Text("marmoset".into())], vec![], vec![]] {
        ui.begin(Vec2::new(1400.0, 1000.0), 1.0, 0.5);
        ui.input.keys = keys;
        shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
    }
    let rows: Vec<&str> = ui.access.iter().filter(|a| a.key.starts_with("menu:")).map(|a| a.label.as_str()).collect();
    assert!(rows.first().is_some_and(|r| r.starts_with("Chat\u{A0}")) && !rows.iter().any(|r| r.contains("Marmoset")), "{rows:?}");
}

#[test]
fn a_masked_window_looks_the_same_whatever_the_names_are() {
    let _one = crate::remote::ASKING.lock().unwrap_or_else(|e| e.into_inner());
    fn seen(layout: &str, names: [&str; 22]) -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
        let mut all = std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
        for (view, texts) in private_views(layout, privacy::ALWAYS, names, "nothing") {
            all.entry(view).or_default().extend(texts.iter().filter(|t| !t.starts_with("Loading") && !t.starts_with("Could not list the servers")).map(|t| {
                let mut parts = t.split('\u{A0}');
                let first = parts.next().unwrap_or_default().to_string();
                let all = parts.fold(first, |s, p| s + "#" + p.trim_start_matches(|c: char| c.is_ascii_digit()));
                all.split(' ').map(|w| if w.trim_end_matches(['.', ',']).strip_suffix(['s', 'm']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) { "time" } else { w }).collect::<Vec<_>>().join(" ").replace("time time", "time")
            }));
        }
        all
    }
    let turned = |by: usize| std::array::from_fn(|i| ODD[(i + by) % ODD.len()]);
    type Seen = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;
    let apart = |a: &Seen, b: &Seen| a.iter().flat_map(|(view, texts)| texts.symmetric_difference(&b[view]).map(move |t| (t.clone(), view.clone()))).collect::<std::collections::BTreeSet<_>>();
    std::thread::scope(|s| {
        for layout in ["orbit", "console"] {
            let plain = s.spawn(move || seen(layout, NAMES));
            let odd: Vec<_> = [0, 5, 11, 16].map(|by| (by, s.spawn(move || seen(layout, turned(by))))).into_iter().collect();
            let plain = plain.join().unwrap();
            for (by, o) in odd {
                let mut differs = apart(&plain, &o.join().unwrap());
                for _ in 0..3 {
                    if !differs.is_empty() {
                        let again = apart(&seen(layout, NAMES), &seen(layout, turned(by)));
                        differs.retain(|d| again.contains(d));
                    }
                }
                assert!(differs.is_empty(), "{layout}: {differs:#?}");
            }
        }
    });
}
