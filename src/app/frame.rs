use crate::*;

const AMBIENT_FRAME: Duration = Duration::from_millis(66);
// while another window has focus, working strands animate at 30 fps and the idle scene at 10 fps, so a Nova left open costs half the GPU
const BACKGROUND_ANIMATED: Duration = Duration::from_millis(33);
const BACKGROUND_AMBIENT: Duration = Duration::from_millis(100);
const REST_FRAME: Duration = Duration::from_millis(950);
const REST_AFTER: Duration = Duration::from_secs(10);
pub(crate) const UNSEEN: f32 = 1.5;
const ANIMATED_FRAME: Duration = Duration::from_millis(16);
const CROWD: usize = 3000;
// closer than half the home distance the strands' drift is several pixels a second, so adaptive draws at the display's rate
const CLOSE_UP: f32 = 0.5;
const POLL: Duration = Duration::from_millis(900);
const FOLDER_LABEL_GAP: f32 = 1.2;

impl State {
    pub(crate) fn step(&mut self) {
        if self.hold > 0 {
            self.hold -= 1;
            return;
        }
        let Some(step) = self.script.pop_front() else { return };
        let (op, arg) = step.split_once(':').unwrap_or((&step, ""));
        let named = [
            NamedKey::Enter,
            NamedKey::Escape,
            NamedKey::Tab,
            NamedKey::ArrowDown,
            NamedKey::ArrowUp,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Backspace,
            NamedKey::F6,
            NamedKey::F2,
            NamedKey::Delete,
        ];
        match op {
            "move" => {
                let mut v = arg.split(',').filter_map(|v| v.parse().ok());
                let p = Vec2::new(v.next().unwrap_or(0.5), v.next().unwrap_or(0.5));
                self.pointer(Some(p * self.renderer.size()));
            }
            "strand" => {
                self.scene.sleep(false, &self.store);
                let titled = || self.scene.strands.iter().position(|s| self.store.get(&s.id).is_some_and(|a| a.title.contains(arg)));
                let s = arg.parse().ok().or_else(titled).and_then(|i: usize| self.scene.strands.get(i));
                let at = s.and_then(|s| self.scene.camera.project(s.rest(POINTS * 2 / 3, self.scene.time), self.renderer.size()));
                self.pointer(at.map(|p| p.0));
            }
            "down" => self.button(true),
            "up" => self.button(false),
            "secondary" => self.ui.input.secondary = true,
            "release" => self.shell.unpeek(),
            "wheel" => self.wheel(arg.parse().unwrap_or(0.0)),
            "wait" => self.hold = arg.parse().unwrap_or(0),
            "await" if !self.store.agents.iter().any(|a| a.status.label() == arg) => self.script.push_front(step.clone()),
            "await" => {}
            "text" => arg.chars().for_each(|c| self.key(Key::Text(c.into()))),
            "ctrl" => self.key(Key::Shortcut(format!("Ctrl+{}", arg.to_uppercase()))),
            "alt" => self.key(Key::Shortcut(format!("Alt+{}", arg.to_uppercase()))),
            "chord" => self.key(Key::Shortcut(arg.into())),
            "mods" => {
                let held = |name| arg.split('+').any(|m| m.eq_ignore_ascii_case(name));
                let mut m = ModifiersState::empty();
                m.set(ModifiersState::CONTROL, held("ctrl"));
                m.set(ModifiersState::SHIFT, held("shift"));
                m.set(ModifiersState::ALT, held("alt"));
                self.ui.input.mods = m;
            }
            "call" if !self.shell.config.calls && !arg.starts_with(calls::TIME) && !arg.starts_with(goal::TOOL) && !arg.starts_with("preview_") && !arg.starts_with(computer::PREFIX) => eprintln!("call\tthe switch is off"),
            "call" => {
                let caller = self.shell.showing().map(String::from).or_else(|| self.selected.clone()).or_else(|| self.store.agents.iter().find(|a| a.parent.is_none()).map(|a| a.id.clone())).unwrap_or_default();
                let (tool, args) = arg.split_once(' ').unwrap_or((arg, "{}"));
                let (reply, said) = channel();
                self.call(calls::Call { caller, tool: tool.into(), args: serde_json::from_str(args).unwrap_or_default(), reply, gate: Default::default() });
                let (tool, later) = (tool.to_string(), tool == "start_chat" || tool.starts_with("preview_") || tool.starts_with(computer::PREFIX));
                let print = move || eprintln!("call\t{tool}\t{}", if later { said.recv_timeout(Duration::from_secs(30)).ok() } else { said.try_recv().ok() }.map_or_else(|| "waiting".into(), |r| r.unwrap_or_else(|e| e)).replace('\n', " | "));
                if later {
                    std::thread::spawn(print);
                } else {
                    print();
                }
            }
            "quick" => platform::send(TrayEvent::Quick),
            #[cfg(windows)]
            "pill" if self.demo => pill::demo(arg),
            "gpu-lost" if self.demo => self.renderer.lose(),
            "leave" => self.shell.ask_leave(&mut self.ui, arg == "update"),
            "line" if self.demo => {
                let chat = self.shell.showing().map(String::from).or_else(|| self.selected.clone()).or_else(|| self.store.agents.iter().find(|a| a.parent.is_none()).map(|a| a.id.clone())).unwrap_or_default();
                match serde_json::from_str::<Value>(&arg.replace('\'', "\"")) {
                    Ok(v) => {
                        _ = self.lines.0.send((chat, Some(v)));
                        self.pump();
                    }
                    Err(e) => eprintln!("line\t{e}"),
                }
            }
            "dump" => self.ui.access.iter().chain(self.quick.access()).for_each(|a| eprintln!("{}\t{}\t{},{},{},{}", a.key, a.label, a.rect.x, a.rect.y, a.rect.w, a.rect.h)),
            "setup" => self.shell.demo_setup(&mut self.ui, arg),
            "askpass" if self.demo => remote::demo_ask(arg),
            "paste" if self.demo => self.shell.demo_paste(&mut self.ui, arg.parse().unwrap_or(40)),
            "notes" => self.shell.demo_notes(&mut self.ui, arg),
            "limit" => {
                let now = util::now();
                let Some(id) = self.store.agents.iter().find(|a| a.parent.is_none() && a.title.contains(arg)).map(|a| a.id.clone()) else { return };
                for e in [AgentEvent::Limited(Some(now + 3600)), AgentEvent::Failed("API error: rate limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
                    self.store.apply(&id, e);
                }
                self.await_reset(&id);
                self.on_limit(&id);
            }
            "simulator" if self.demo => self.shell.previews.phones.demo(std::path::Path::new(arg)),
            "reset" if self.demo => {
                for r in &mut self.resets {
                    self.store.apply(&r.0, AgentEvent::Limited(Some(1)));
                    r.1 = 1;
                }
            }
            "blur" => self.focused = false,
            "stats" => self.print_stats(arg),
            "toast" => self.toasted(arg, true),
            "hoverfile" => self.dropping = true,
            "leavefile" => {
                self.dropping = false;
                self.shell.drag_end(false);
            }
            "dropfile" => self.dropped(std::path::Path::new(arg)),
            "click" => {
                if let Some(a) = self.ui.access.iter().find(|a| a.label.contains(arg)) {
                    let target = node_id(&a.key);
                    self.access_event(accesskit_winit::WindowEvent::ActionRequested(accesskit::ActionRequest {
                        action: accesskit::Action::Click,
                        target_tree: TreeId::ROOT,
                        target_node: target,
                        data: None,
                    }));
                }
            }
            "key" => match named.into_iter().find(|n| format!("{n:?}") == arg) {
                Some(n) => self.key(Key::Named(n)),
                None => eprintln!("unknown key {arg}"),
            },
            _ => eprintln!("unknown script step {step}"),
        }
    }

    pub(crate) fn key(&mut self, key: Key) {
        let Some(key) = self.quick.typed(key, self.ui.input.mods) else { return };
        if self.ring_key(&key) {
            return;
        }
        if self.shell.wants_keys() || (key == Key::Named(NamedKey::Escape) && self.shell.lists_sessions()) {
            return self.ui.input.keys.push(key);
        }
        let held = match &key {
            Key::Text(t) if t == " " => "Space",
            Key::Shortcut(c) => c,
            _ => "",
        };
        if !held.is_empty() && held == self.shell.config.key("peek") {
            if let Some((id, at)) = &self.hover {
                self.shell.peek(id, *at);
            }
            return;
        }
        let vault = self.shell.in_vault();
        let cam = &mut self.scene.camera;
        match key {
            Key::Text(t) if t == "/" && !vault => self.shell.open_prompt(&mut self.ui, "/"),
            Key::Named(NamedKey::Tab) => self.shell.focus_bar(),
            Key::Shortcut(c) if c == self.shell.config.key("next_agent") => self.cycle(false),
            Key::Shortcut(c) if c == self.shell.config.key("prev_agent") => self.cycle(true),
            Key::Shortcut(c) if c == "Ctrl+V" => {
                if vault {
                    self.shell.sky.typing = true;
                } else {
                    self.shell.open_prompt(&mut self.ui, "");
                }
                self.ui.input.keys.push(Key::Shortcut(c));
            }
            Key::Named(NamedKey::Enter) if self.selected.is_none() && self.shell.resume_offer.is_some() => self.act(Some(Action::Interrupted(true))),
            Key::Named(NamedKey::Escape) if self.shell.resume_offer.is_some() => self.act(Some(Action::Interrupted(false))),
            Key::Named(NamedKey::Enter | NamedKey::Escape) if vault => self.ui.input.keys.push(key),
            Key::Named(NamedKey::Enter) => match self.selected.clone() {
                Some(id) => self.open_strand(id),
                None => self.shell.open_prompt(&mut self.ui, ""),
            },
            Key::Named(NamedKey::Escape) => (self.selected, self.hover) = (None, None),
            Key::Named(NamedKey::F6) => self.shell.focus_bar(),
            Key::Text(t) if t == "+" || t == "=" => cam.zoom(1.0),
            Key::Text(t) if t == "-" => cam.zoom(-1.0),
            Key::Text(t) if vault && !t.trim().is_empty() && !t.chars().any(char::is_control) => {
                self.shell.sky.typing = true;
                self.ui.input.keys.push(Key::Text(t));
            }
            Key::Text(t) if !t.trim().is_empty() && !t.chars().any(char::is_control) => self.shell.open_prompt(&mut self.ui, &t),
            Key::Named(NamedKey::ArrowLeft) => cam.orbit(-40.0, 0.0),
            Key::Named(NamedKey::ArrowRight) => cam.orbit(40.0, 0.0),
            Key::Named(NamedKey::ArrowUp) => cam.orbit(0.0, -40.0),
            Key::Named(NamedKey::ArrowDown) => cam.orbit(0.0, 40.0),
            copy @ Key::Shortcut(_) => self.ui.input.keys.push(copy),
            _ => {}
        }
    }

    pub(crate) fn pace(&self) -> (Instant, Option<Instant>) {
        let typed = self.last_input.elapsed() < INPUT_ACTIVE;
        let busy = !self.calling.is_empty() || !self.script.is_empty() || self.hold > 0 || self.dropping || !self.shell.reading.is_empty() || self.resuming.is_some();
        let covered = self.shell.covers_scene();
        let vault = self.shell.sky.galaxy.full();
        let close = !covered && !vault && self.scene.camera.home_ratio() < CLOSE_UP && !self.scene.reduced;
        let scene = !covered && if vault { !self.scene.camera.settled() } else { self.scene.animating() };
        let moving = scene || self.shell.sky.animating() || self.ui.counting() || self.ui.breathing || self.ui.unsettled;
        let (cap, pulsing) = (self.shell.config.frame_cap(), self.ui.pulsing());
        let fast = if self.focused && self.scene.strands.len() < CROWD { ANIMATED_FRAME.max(self.display_frame) } else { BACKGROUND_ANIMATED };
        let ambient = if self.focused { AMBIENT_FRAME } else { BACKGROUND_AMBIENT };
        let still = self.renderer.calm() && !moving && !busy && !close && !self.stale && (pulsing.is_none() || self.shell.flat());
        if self.covered && !busy {
            return (self.last_frame + REST_FRAME, None);
        }
        let step = match cap {
            _ if still && typed => BACKGROUND_ANIMATED,
            _ if still && (self.ui.live || self.last_input.elapsed() < REST_AFTER) => CALM_FRAME,
            _ if still => REST_FRAME,
            Some(_) => return (self.due, None),
            None if busy || close || typed => self.display_frame,
            None if moving || self.stale || pulsing == Some(true) => fast,
            None => ambient,
        };
        let again = pulsing.filter(|_| still).map(|swift| self.last_drawn + cap.unwrap_or(if swift { fast } else { ambient }));
        (self.last_frame + step, again)
    }

    pub(crate) fn frame(&mut self, report: bool) {
        let _step = stall::step("a frame");
        if self.renderer.lost() {
            self.renew_renderer();
        }
        let start = Instant::now();
        if self.pace().1.is_some() && self.pace().0 > start {
            return self.replay(report);
        }
        self.stale = false;
        self.scene.sleep(self.shell.flat(), &self.store);
        #[cfg(windows)]
        self.watch_sharing();
        let passed = (start - self.last_frame).as_secs_f32().min(1.0);
        let dt = passed.min(0.1);
        let gap = (start - self.last_drawn).as_secs_f32();
        (self.last_frame, self.last_drawn) = (start, start);
        if let Some(cap) = self.shell.config.frame_cap() {
            // frames start on a vsync after their due time, so pacing from due times rather than from the last frame keeps the average at the cap
            self.due = (self.due + cap).max(start + self.display_frame);
        }
        let every = if self.awaits_read() { POLL_SOON } else { POLL };
        if self.polled.is_none_or(|t| t.elapsed() >= every) {
            self.poll();
        }
        for id in self.shell.diffed_threads().into_iter().chain(self.shell.peeking().map(String::from)).chain(self.shell.aims()) {
            self.watchers.iter_mut().for_each(|w| w.whole(&mut self.store, &id, false));
        }
        let polled = Instant::now();
        self.step();
        if let Some(chord) = self.shell.replay.take() {
            self.key(Key::Shortcut(chord));
        }
        if self.dropping {
            // winit reports no cursor while files are dragged over the window
            let at = if self.scripted { self.cursor } else { platform::cursor_in(platform::hwnd(&self.window)).or(self.cursor) };
            if !self.scripted {
                self.pointer(at);
            }
            self.shell.drag_over(&mut self.ui, at);
        }
        if let Some((id, since)) = self.shell.fly.take().filter(|f| !self.shell.in_vault() && f.1.elapsed() < OPEN_WAIT && !self.shell.covers_scene()) {
            match self.scene.strands.iter().find(|s| s.id == id).map(|s| s.goal()) {
                Some(tip) => self.scene.camera.face(tip, self.scene.reduced),
                None => self.shell.fly = Some((id, since)),
            }
        }
        self.fly();
        self.bend(dt);
        let ray = self.cursor_ray().filter(|_| self.shell.config.bend_strands);
        if !self.shell.covers_scene() {
            if self.shell.sky.galaxy.full() {
                self.scene.camera.update(dt);
            } else {
                self.scene.update(dt, ray);
            }
        }
        self.update_hover(dt);
        let simulated = Instant::now();
        let (scale, size) = (self.window.scale_factor() as f32, self.renderer.size());
        let zoom = self.shell.zoom_for(size / (scale * self.text_scale));
        self.ui.begin(size, scale * self.text_scale * zoom, dt);
        self.ui.time += passed - dt;
        self.ui.passed = passed;
        self.ui.clock = self.born.elapsed().as_secs_f64();
        if gap > UNSEEN {
            self.ui.forget_counts();
        }
        let now = util::now();
        let mut tips = Vec::new();
        let store = &self.store;
        let agent_of = |s: &scene::strand::Strand| store.agents.get(s.agent).filter(|a| a.id == s.id).or_else(|| store.get(&s.id).filter(|_| !s.id.is_empty()));
        let project = self.scene.camera.projector(size);
        let mut folders: Vec<(Vec2, String)> = Vec::new();
        let (mut seen, mut drawn) = (HashSet::new(), 0);
        let strands = if self.shell.sky.galaxy.full() || self.shell.flat() { &[][..] } else { &self.scene.strands[..] };
        let mut longest: Vec<(f32, Vec3)> = strands.iter().filter(|s| s.branch.is_none()).map(|s| (s.length, s.dir)).collect();
        longest.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for s in strands {
            let Some(a) = agent_of(s) else { continue };
            drawn += 1;
            if s.branch.is_none() && seen.insert(a.home.as_os_str()) {
                if !self.places.contains_key(a.home.as_os_str()) {
                    self.places.insert(a.home.as_os_str().into(), (config::folder_name(&a.home).unwrap_or("no folder".into()), folder_dir(&a.home)));
                }
                let (name, dir) = self.places[a.home.as_os_str()].clone();
                let name = config::folder_shown(&a.home).filter(|_| privacy::on()).unwrap_or(name);
                let reach = longest.iter().find(|s| s.1.dot(dir) > 0.8).map_or(0.0, |s| s.0) + FOLDER_LABEL_GAP;
                if let Some((pos, _)) = project(dir * reach) {
                    folders.push((pos, name));
                }
            }
            let Some((pos, depth)) = project(s.pts[POINTS - 1]) else { continue };
            let r = 12.0 * scale;
            if (self.read_aloud || self.scripted) && self.shell.config.layout == "orbit" {
                let named = privacy::agent(a);
                let title = if a.title.is_empty() { "Untitled agent" } else { &*named };
                self.ui.describe(format!("strand:{}", a.id), Role::Button, format!("{title}, {}", a.status.label()), ui::Rect::new(pos.x - r, pos.y - r, r * 2.0, r * 2.0));
            }
            // a label reaches right of its tip, so only tips far outside the window have nothing to draw
            if pos.x < -400.0 * scale || pos.x > size.x + r || pos.y < -r || pos.y > size.y + r {
                continue;
            }
            tips.push(Tip { id: &a.id, pos, depth, fade: s.fade, title: &a.title, mode: self.shell.moded.get(&a.id).map_or("", |m| ui::bar::mode_icon(m)), status: a.status, selected: self.selected.as_ref() == Some(&a.id), sub: s.branch.is_some(), hover: self.hover.as_ref().is_some_and(|h| h.0 == a.id), folder: &a.home });
        }
        let hidden = self.store.agents.len().saturating_sub(drawn) + self.watchers.iter().map(|w| w.waiting).sum::<usize>();
        if hidden > 0 && !self.shell.in_vault() {
            let (centre, radius) = self.nucleus();
            folders.push((centre + Vec2::Y * (radius + 18.0 * scale), format!("{} hidden", ui::inspect::plural(hidden, "agent"))));
        }
        self.shell.sky.lens = self.scene.camera.view_proj(size.x / size.y);
        let drivers = &self.drivers;
        let view = View {
            store: &self.store,
            now,
            hover: self.hover.as_ref().map(|(id, at)| (id.as_str(), *at)),
            live: &|id| drivers.iter().any(|d| d.id == id),
            tips,
            folders,
            maximized: self.window.is_maximized(),
            nucleus: self.scene.strands.is_empty().then(|| self.nucleus()),
        };
        self.shell.system.pids = drivers.iter().filter_map(|d| Some((d.id.clone(), d.pid()?))).collect();
        let action = {
            let _step = stall::step("laying out");
            self.shell.build(&mut self.ui, view)
        };
        self.draw_ring();
        if self.ui.lit() != self.framed {
            self.framed = self.ui.lit();
            platform::frame_color(platform::hwnd(&self.window), self.framed);
        }
        self.shell.previews.place(&self.ui, false);
        self.shell.apps.place(&self.ui, &self.shell.previews);
        self.ask_pages();
        let acted = action.is_some();
        self.act(action);
        if acted {
            self.share();
        }
        if let Some(folder) = self.shell.want.take() {
            match self.shell.repos.demo.is_some() {
                true => self.learn_commands(folder, agents::demo::commands()),
                false => self.probe(folder),
            }
        }
        let show = self.shell.config.key("show");
        if show != self.show_key {
            if self.tray.as_ref().is_some_and(|t| !t.set_hotkey(platform::SHOW_HOTKEY, show)) {
                self.shell.notice = Some(format!("{show} is taken by another app, so it cannot show Nova"));
            }
            self.show_key = show.to_string();
        }
        let quick = self.shell.config.key("quick");
        if quick != self.quick.key {
            if self.tray.as_ref().is_some_and(|t| !t.set_hotkey(platform::QUICK_HOTKEY, quick)) && !quick.is_empty() {
                self.shell.notice = Some(format!("{quick} is taken by another app, so it cannot start a chat from anywhere"));
            }
            self.quick.key = quick.to_string();
        }
        #[cfg(windows)]
        {
            let pilot = if self.shell.config.computer && !self.demo { self.shell.config.key("pilot") } else { "" };
            if pilot != self.pilot_key {
                if self.tray.as_ref().is_some_and(|t| !t.set_hotkey(platform::PILOT_HOTKEY, pilot)) && !pilot.is_empty() {
                    (self.shell.notice_ok, self.shell.notice) = (false, Some(format!("{pilot} is taken by another app, so it cannot control your computer by voice: pick another key in Settings > Hotkeys")));
                }
                self.pilot_key = pilot.to_string();
            }
        }
        self.show_cursor();
        let access = &mut self.access;
        let (ui, shell, selected) = (&self.ui, &self.shell, &self.selected);
        let mut read = false;
        access.update_if_active(|| {
            read = true;
            State::tree_of(ui, shell, selected)
        });
        // strands are described only while a screen reader listens: two strings each, every frame
        self.read_aloud = read;
        if self.ime != (self.shell.prompt_open() || self.shell.sky.typing) {
            self.ime = !self.ime;
            self.window.set_ime_allowed(self.ime);
        }
        let caret = self.ui.caret.filter(|_| self.ime).map(|c| (c.x as i32, (c.y + c.h) as i32));
        if let Some((x, y)) = caret.filter(|c| self.ime_at != Some(*c)) {
            self.window.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(1, 1));
        }
        self.ime_at = caret;
        let built = Instant::now();
        (self.scene.blink, self.scene.shown_stars) = (self.shell.config.blinking_stars, self.shell.config.stars());
        let drawing = stall::step("drawing");
        let waited = self.renderer.render(&self.scene, &self.shell.sky.galaxy, &mut self.ui, scale, (self.lens, if self.shell.config.bend_space { self.lens_on } else { 0.0 }), !self.shell.zoomed(), self.shell.flat());
        drop(drawing);
        self.ui.end();
        if !report {
            return;
        }
        self.count_frame(start, gap, waited, [polled - start, simulated - polled, built - simulated, built.elapsed().saturating_sub(waited)]);
    }

    pub(crate) fn replay(&mut self, report: bool) {
        let start = Instant::now();
        let gap = (start - std::mem::replace(&mut self.last_drawn, start)).as_secs_f32();
        self.ui.clock = self.born.elapsed().as_secs_f64();
        let waited = self.renderer.replay(&mut self.ui);
        if report {
            self.count_frame(start, gap, waited, [Duration::ZERO, Duration::ZERO, Duration::ZERO, start.elapsed().saturating_sub(waited)]);
        }
    }

    fn count_frame(&mut self, start: Instant, gap: f32, waited: Duration, parts: [Duration; 4]) {
        let s = &mut self.stats;
        s.since.get_or_insert(start);
        s.frames += 1;
        let work = start.elapsed().saturating_sub(waited);
        s.work += work;
        s.each.push([work.as_secs_f32() * 1000.0, gap * 1000.0]);
        for (part, spent) in s.parts.iter_mut().zip(parts) {
            *part += spent;
        }
        if !self.script.iter().any(|s| s.starts_with("stats:")) && self.stats.since.is_some_and(|s| start - s >= Duration::from_secs(1)) {
            self.print_stats("");
        }
    }

    fn print_stats(&mut self, name: &str) {
        let mut s = std::mem::take(&mut self.stats);
        let (Some(since), frames) = (s.since, s.frames as f64) else { return };
        let fps = frames / since.elapsed().as_secs_f64();
        let ms = s.work.as_secs_f64() * 1000.0 / frames;
        let [poll, scene, ui, render] = s.parts.map(|p| p.as_secs_f64() * 1000.0 / frames);
        let (work, gaps) = (s.spread(0), s.spread(1));
        println!("{name}{}fps {fps:.1}  cpu/frame {ms:.2} ms ({work}; poll {poll:.2}, scene {scene:.2}, ui {ui:.2}, render {render:.2})  gap ms ({gaps})  strands {}  agents {}", if name.is_empty() { "" } else { "  " }, self.scene.strands.len(), self.store.agents.len());
    }
}
