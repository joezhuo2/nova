use super::driver::{Driver, Launch};
use super::watch::Watcher;
use super::{Agent, AgentEvent, Source, Store};
use crate::modes::{Modes, Next, Watch};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

enum Msg {
    Line(String, Option<Value>),
    Input(String),
}

fn summary(a: &Agent) -> String {
    let (added, removed) = a.files.values().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed));
    let mut line = format!(
        "{}{} [{}] {} {} {} \"{}\" in {} | ctx {:.1}% tok {} turns {:.1}s | files {} +{} -{}",
        a.parent.as_ref().map_or(String::new(), |p| format!("  └ {} > ", &p[..p.len().min(8)])),
        &a.id[..a.id.len().min(8)],
        a.status.label(),
        if a.source == Source::Spawned { "spawned" } else { "external" },
        a.model,
        a.effort.as_deref().unwrap_or("-"),
        a.title,
        a.folder.display(),
        a.context_pct(),
        a.tokens,
        a.duration_ms as f64 / 1000.0,
        a.files.len(),
        added,
        removed,
    );
    if !a.mode.is_empty() {
        line += &format!(" | mode {}", a.mode);
    }
    if let Some(step) = a.steps.back() {
        line += &format!(" | {} {}", step.tool, step.arg);
    }
    if let Some(ended) = a.ended {
        line += &format!(" | ended after {}s", ended.duration_since(a.started).unwrap_or_default().as_secs());
    }
    if let Some(p) = &a.pending_permission {
        line += &format!(" | allow {} {}? (y/n)", p.tool, p.description);
    }
    line
}

fn input(driver: &mut Driver, store: &mut Store, text: &str) -> io::Result<()> {
    let pending = store.get(&driver.id).and_then(|a| a.pending_permission.clone());
    if let (Some(p), "y" | "n") = (&pending, text) {
        driver.answer(p, text == "y", None)?;
        store.apply(&driver.id, AgentEvent::Permission(None));
        Ok(())
    } else if let Some(model) = text.strip_prefix("/model ") {
        driver.set_model(model).map(drop)
    } else if let Some(mode) = text.strip_prefix("/mode ") {
        driver.set_mode(mode)
    } else if text.is_empty() {
        Ok(())
    } else {
        driver.prompt(text, true).map(drop)
    }
}

pub fn run(mut args: impl Iterator<Item = String>) {
    let mut launch = Launch { folder: ".".into(), model: None, effort: None, mode: None, resume: None, fork: false, args: Vec::new(), env: Vec::new(), modes: Modes::default(), standards: String::new(), login: String::new() };
    let (mut prompt, mut once) = (None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--prompt" => prompt = args.next(),
            "--cwd" => launch.folder = args.next().unwrap_or_default().into(),
            "--model" => launch.model = args.next(),
            "--effort" => launch.effort = args.next(),
            "--mode" => launch.mode = args.next(),
            "--fast" => launch.modes.fast = true,
            "--persistent" => launch.modes.persistent = true,
            "--eco" => launch.modes.eco = true,
            "--feather" => launch.modes.feather = true,
            "--once" => once = true,
            "--" => launch.args.extend(args.by_ref()),
            _ => eprintln!("unknown argument {arg}"),
        }
    }

    crate::local::set_servers(&crate::config::Config::load().servers);
    let model = launch.model.clone().unwrap_or_default();
    let (told, mut watch) = (launch.modes.text(&model), launch.modes.own(&model).persistent.then(Watch::new));
    if !told.is_empty() {
        launch.args.extend(["--append-system-prompt".into(), told]);
    }
    launch.effort = launch.effort.map(|e| launch.modes.effort(&model, &e));

    let (tx, rx) = mpsc::channel();
    let mut store = Store::default();
    let mut driver = prompt.map(|prompt| {
        let lines = tx.clone();
        let mut d = Driver::spawn(launch.id(), &launch, || (), move |id, line| drop(lines.send(Msg::Line(id.into(), line))));
        let init = AgentEvent::Init {
            source: Source::Spawned,
            folder: launch.folder.clone(),
            model: launch.model.clone().unwrap_or_default(),
            mode: launch.mode.clone().unwrap_or_default(),
        };
        store.apply(&d.id, init);
        if let Some(effort) = launch.effort.clone() {
            store.apply(&d.id, AgentEvent::Effort(effort));
        }
        store.apply(&d.id, AgentEvent::Title(prompt.chars().take(60).collect()));
        d.prompt(&prompt, true).expect("send prompt");
        d
    });
    let inputs = tx.clone();
    std::thread::spawn(move || {
        for line in io::stdin().lines().map_while(Result::ok) {
            drop(inputs.send(Msg::Input(line)));
        }
    });

    println!("y/n answers a permission, /model <m>, /mode <m>, /quit; any other line is a follow-up prompt");
    let home = std::env::home_dir().expect("home directory").join(".claude");
    let mut kiro = super::kiro::Workers::new(home.with_file_name(".kiro"));
    let mut watcher = Watcher::new(home);
    let mut shown = HashMap::new();
    let mut polled: Option<Instant> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Msg::Line(_, Some(line))) if line["type"] == super::driver::FAILED => {
                eprintln!("start claude: {}", line["said"].as_str().unwrap_or_default());
                break;
            }
            Ok(Msg::Line(id, Some(line))) => {
                store.apply_live(&id, &line);
                if once && (line["type"] == "result" || line["type"] == "assistant") {
                    println!("{line}");
                }
                if let Some(w) = &mut watch {
                    w.hear(&line);
                }
                if line["type"] == "result" {
                    let next = watch.as_mut().map_or(Next::Rest, |w| w.turn_end(&line, store.get(&id).is_some_and(|a| !a.tasks.is_empty())));
                    match (next, &mut driver) {
                        (Next::Send(text), Some(d)) => {
                            println!("nova: {text}");
                            d.prompt(text, true).map(drop).unwrap_or_else(|e| eprintln!("send failed: {e}"));
                        }
                        _ if once => break,
                        _ => {}
                    }
                }
            }
            Ok(Msg::Line(id, None)) => {
                store.apply(&id, AgentEvent::Exited);
                driver = None;
            }
            Ok(Msg::Input(text)) if text.trim() == "/quit" => break,
            Ok(Msg::Input(text)) => {
                if let Some(d) = &mut driver {
                    input(d, &mut store, text.trim()).unwrap_or_else(|e| eprintln!("send failed: {e}"));
                }
            }
            Err(_) => {}
        }
        if polled.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            watcher.poll(&mut store);
            kiro.poll(&mut store, true);
            polled = Some(Instant::now());
        }
        let usage = store.usage.map(|u| {
            let pct = |w: super::Window| format!("{:.0}% (resets {})", w.used * 100.0, w.resets_at);
            ("usage".to_string(), format!("usage 5h {} 7d {}", pct(u.five_hour), pct(u.seven_day)))
        });
        let limits = store.limits.iter().map(|(p, l)| (format!("limits:{p}"), format!("{p} {}", l.iter().map(|(n, w)| format!("{n} {:.0}%", w.used * 100.0)).collect::<Vec<_>>().join(" "))));
        for (key, line) in store.agents.iter().map(|a| (a.id.clone(), summary(a))).chain(usage).chain(limits) {
            if shown.get(&key) != Some(&line) {
                println!("{line}");
                shown.insert(key, line);
            }
        }
    }
}
