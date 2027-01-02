use crate::*;

const GPU_TRIES: u32 = 20;
const GPU_WAIT: Duration = Duration::from_millis(500);
const UPDATE_RETRY: Duration = Duration::from_secs(600);

impl State {
    pub(crate) fn show(&mut self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.focus_window();
        self.hidden = false;
        self.window.request_redraw();
    }

    pub(crate) fn hide(&mut self) {
        // with no tray to reopen it from, hiding would lose the window, so closing quits
        if self.tray.is_none() {
            _ = self.proxy.send_event(UserEvent::Tray(TrayEvent::Quit));
            return;
        }
        if !self.shell.config.tray_notice && self.shell.config.tells(toast::Kind::Running) {
            self.toast(&toast::note(toast::Kind::Running, "Nova is still running", "Agents keep working. Click the tray icon to reopen Nova, right-click it to quit."));
            self.shell.config.tray_notice = true;
        }
        self.save_window();
        self.shell.save_drafts(&self.ui);
        self.window.set_visible(false);
        self.hidden = true;
        self.trim_at = Some(Instant::now());
    }

    pub(crate) fn track_window(&mut self) {
        let w = &self.window;
        // the swap chain does not always hold frames to the display rate, so the loop paces them itself
        let hertz = w.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map_or(60.0, |m| m as f64 / 1000.0);
        self.display_frame = Duration::from_secs_f64(0.9 / hertz.max(30.0));
        if w.is_maximized() || w.is_minimized() == Some(true) || !w.is_visible().unwrap_or(true) {
            return;
        }
        if let Ok(p) = w.outer_position() {
            let size = w.inner_size();
            self.normal = Some([p.x, p.y, size.width as i32, size.height as i32]);
        }
    }

    fn save_window(&mut self) {
        let c = &mut self.shell.config;
        (c.window, c.maximized) = (self.normal.or(c.window), self.window.is_maximized());
        c.save();
    }

    pub(crate) fn may_quit(&mut self, update: bool) -> bool {
        let busy = self.drivers.iter().any(|d| self.store.get(&d.id).is_some_and(|a| a.busy()));
        let sure = std::mem::take(&mut self.leave_ok);
        if (busy || self.shell.unsaved()) && !sure {
            self.show();
            self.shell.ask_leave(&mut self.ui, update);
            return false;
        }
        if !self.hidden {
            self.save_window();
        }
        true
    }

    pub(crate) fn tray_event(&mut self, e: TrayEvent) -> bool {
        match e {
            TrayEvent::Show => self.show(),
            TrayEvent::Toggle if self.hidden || !self.focused => self.show(),
            TrayEvent::Toggle => self.hide(),
            TrayEvent::Quit => return self.may_quit(false),
            TrayEvent::Update if update::ready() => self.install_update(true),
            TrayEvent::Update if matches!(update::state(), update::State::Found { .. }) => update::download(true),
            TrayEvent::Update => update::check(true),
            TrayEvent::Checked { manual, ok } => {
                if !ok {
                    self.update_at = self.update_at.map(|_| Instant::now() + UPDATE_RETRY);
                }
                let auto = self.installs_updates();
                if auto && matches!(update::state(), update::State::Found { .. }) {
                    update::download(false);
                }
                let note = match update::state() {
                    update::State::Downloading(_) if !manual => None,
                    update::State::Downloading(version) => Some((true, "Update found", format!("Nova v{version} is downloading. It installs once you have been away for a few minutes, or when you quit."))),
                    update::State::Found { version, .. } => Some((true, "Update found", format!("Nova v{version} is ready. Install it from the More menu."))),
                    _ if !manual => None,
                    _ if ok => Some((true, "Nova is up to date", format!("v{} is the latest version.", env!("CARGO_PKG_VERSION")))),
                    _ => Some((false, "Could not check for updates", "GitHub could not be reached, or Nova has no release yet.".into())),
                };
                match note {
                    Some((good, title, text)) if manual && self.focused => (self.shell.notice_ok, self.shell.notice) = (good, Some(format!("{title}. {text}"))),
                    Some((_, title, text)) if manual => self.toast(&toast::note(toast::Kind::Asked, title, &text)),
                    Some((_, title, text)) => _ = self.notify(toast::note(toast::Kind::Update, title, &text)),
                    None => {}
                }
            }
            TrayEvent::Downloaded { ok: true, manual: true } => self.install_update(true),
            TrayEvent::Downloaded { ok: true, manual: false } => {
                if let update::State::Ready(version) = update::state() {
                    let text = format!("Nova v{version} installs once you have been away for a few minutes and no chat is working, then Nova opens again as it was. Quitting Nova also installs it.");
                    _ = self.notify(toast::Toast { install: true, ..toast::note(toast::Kind::Update, "Update ready", &text) });
                }
            }
            TrayEvent::Downloaded { ok: false, manual: false } => {
                if let update::State::Found { version, .. } = update::state() {
                    _ = self.notify(toast::note(toast::Kind::Update, "Update found", &format!("Nova v{version} is ready. Install it from the More menu.")));
                }
            }
            TrayEvent::FrameRate | TrayEvent::StarDensity | TrayEvent::Privacy | TrayEvent::Theme | TrayEvent::Zoom | TrayEvent::Quick => {}
            TrayEvent::Downloaded { ok: false, manual: true } => self.toast(&toast::note(toast::Kind::Asked, "Update failed", "The download did not finish. Try again from the More menu.")),
            TrayEvent::ReduceMotion | TrayEvent::AlertSound | TrayEvent::AutoUpdate | TrayEvent::InstallUpdates | TrayEvent::HoverTips | TrayEvent::EmptyHint | TrayEvent::CursorTrail | TrayEvent::BendSpace | TrayEvent::BendStrands | TrayEvent::OpenOnSend | TrayEvent::LinksInPreview | TrayEvent::BlinkingStars | TrayEvent::Layout | TrayEvent::UsageNumbers | TrayEvent::UsageLetters | TrayEvent::UsageAlerts | TrayEvent::VimKeys | TrayEvent::ToolsInMessages | TrayEvent::ExpandSteps | TrayEvent::CostEstimate | TrayEvent::StatusChannel | TrayEvent::KeepAwake | TrayEvent::QuietFullscreen | TrayEvent::AlertSubagents | TrayEvent::AlertScripted | TrayEvent::AlertPermission | TrayEvent::AlertQuestion | TrayEvent::AlertPlan | TrayEvent::AlertFinished | TrayEvent::AlertFailed | TrayEvent::AlertLimit | TrayEvent::AlertUpdates | TrayEvent::AlertRunning | TrayEvent::QuietHours | TrayEvent::Notifications => {
                let c = &mut self.shell.config;
                match e {
                    TrayEvent::ReduceMotion => c.reduced_motion = Some(!self.ui.reduced),
                    TrayEvent::AutoUpdate => c.auto_update ^= true,
                    TrayEvent::InstallUpdates => c.install_updates ^= true,
                    TrayEvent::HoverTips => c.hover_tips ^= true,
                    TrayEvent::VimKeys => c.vim ^= true,
                    TrayEvent::ToolsInMessages => c.tools_in_messages ^= true,
                    TrayEvent::ExpandSteps => c.expand_steps ^= true,
                    TrayEvent::CostEstimate => c.cost_estimate ^= true,
                    TrayEvent::StatusChannel => c.status_channel ^= true,
                    TrayEvent::KeepAwake => c.keep_awake ^= true,
                    TrayEvent::QuietFullscreen => c.quiet_fullscreen ^= true,
                    TrayEvent::AlertSubagents => c.alert_subagents ^= true,
                    TrayEvent::AlertScripted => c.alert_scripted ^= true,
                    TrayEvent::QuietHours => c.toggle_quiet(),
                    TrayEvent::EmptyHint => c.empty_hint ^= true,
                    TrayEvent::CursorTrail => c.cursor_trail ^= true,
                    TrayEvent::BendSpace => c.bend_space ^= true,
                    TrayEvent::BendStrands => c.bend_strands ^= true,
                    TrayEvent::OpenOnSend => c.open_on_send ^= true,
                    TrayEvent::LinksInPreview => c.links_in_preview ^= true,
                    TrayEvent::BlinkingStars => c.blinking_stars ^= true,
                    TrayEvent::Layout => c.layout = config::next_layout(&c.layout).into(),
                    TrayEvent::UsageNumbers => c.usage_numbers ^= true,
                    TrayEvent::UsageLetters => c.usage_letters ^= true,
                    TrayEvent::UsageAlerts => c.usage_alerts ^= true,
                    TrayEvent::Notifications => c.notifications ^= true,
                    TrayEvent::AlertPermission => c.alert_permission ^= true,
                    TrayEvent::AlertQuestion => c.alert_question ^= true,
                    TrayEvent::AlertPlan => c.alert_plan ^= true,
                    TrayEvent::AlertFinished => c.alert_finished ^= true,
                    TrayEvent::AlertFailed => c.alert_failed ^= true,
                    TrayEvent::AlertLimit => c.alert_limit ^= true,
                    TrayEvent::AlertUpdates => c.alert_updates ^= true,
                    TrayEvent::AlertRunning => c.alert_running ^= true,
                    _ => c.alert_sound ^= true,
                }
                c.save();
                self.apply_settings();
                for (chat, tag) in unwanted(&mut self.toasted, &self.shell.config) {
                    toast::remove(tag, &chat);
                    self.held.retain(|t| t.tag != tag || t.group != chat);
                }
                if e == TrayEvent::InstallUpdates && self.installs_updates() && matches!(update::state(), update::State::Found { .. }) {
                    update::download(false);
                }
                self.window.request_redraw();
            }
            TrayEvent::Login => platform::toggle_launch_at_login(),
            TrayEvent::Escaped => {
                self.steered.retain(|_, at| at.elapsed() < computer::WATCH);
                let ids: Vec<String> = self.steered.keys().filter(|id| self.store.get(id).is_some_and(|a| a.status == Status::Working)).cloned().collect();
                ids.iter().for_each(|id| self.stop(id));
                #[cfg(windows)]
                let flew = self.flight.take().map(|_| pill::say("Stopped", pill::Mood::Failed)).is_some();
                #[cfg(not(windows))]
                let flew = false;
                if !ids.is_empty() || flew {
                    (self.shell.notice_ok, self.shell.notice) = (true, Some("Esc twice: computer use stopped".into()));
                    self.window.request_redraw();
                }
            }
            #[cfg(windows)]
            TrayEvent::Pilot => {
                if self.shell.config.computer && !self.demo && !self.flight.as_ref().is_some_and(pilot::Flight::answer) {
                    self.flight = None;
                    let c = &self.shell.config;
                    self.flight = Some(pilot::Flight::start(c.key("pilot").into(), c.agent_env(), self.shell.rules.clone(), c.voice.clone()));
                }
            }
            #[cfg(windows)]
            TrayEvent::Piloted => {
                if let Some(end) = self.flight.as_ref().and_then(pilot::Flight::over) {
                    self.flight = None;
                    (self.shell.notice_ok, self.shell.notice) = (end.is_ok(), Some(end.unwrap_or_else(|e| e)));
                    self.window.request_redraw();
                }
            }
            TrayEvent::Handed => {
                for uri in platform::handed() {
                    self.toasted(&uri, Args::plain());
                }
            }
        }
        false
    }

    pub(crate) fn installs_updates(&self) -> bool {
        cfg!(windows) && self.shell.config.install_updates && !self.demo && !self.scripted
    }

    fn install_update(&mut self, relaunch: bool) {
        if !self.may_quit(true) {
            return;
        }
        let chat = self.shell.showing().map(|id| root_of(&self.store, id).to_string());
        match update::run_installer(&update::installer_args(relaunch, self.hidden, chat.as_deref())) {
            Ok(()) => {
                (self.tray, self.channel) = (None, None);
                self.shell.save_drafts(&self.ui);
                if self.tracked {
                    crash::end(relaunch);
                }
                config::finish_saves();
                std::process::exit(0)
            }
            Err(e) => {
                crash::log(&format!("Could not start the update installer: {e}"));
                update::installer_failed();
                self.shell.notice = Some(format!("Could not start the update: {e}. Check for updates in the More menu to download it again"));
            }
        }
    }

    pub(crate) fn idle_update(&mut self) {
        if !self.installs_updates() || !update::ready() {
            return;
        }
        let tick = platform::input_tick();
        if tick != self.input_seen.0 {
            self.input_seen = (tick, Instant::now());
        }
        let working = self.shell.unsaved() || self.drivers.iter().any(|d| self.store.get(&d.id).is_some_and(|a| a.busy() || !a.tasks.is_empty()));
        if update::install_when_idle(true, true, working, self.input_seen.1.elapsed().min(self.last_input.elapsed())) && !self.shell.terminal_busy() && !self.ui.runs_busy() {
            self.install_update(true);
        }
    }

    #[cfg(windows)]
    pub(crate) fn watch_sharing(&mut self) {
        if !self.watching && self.shell.config.privacy == privacy::SHARING {
            let proxy = self.proxy.clone();
            self.watching = true;
            self.shell.sharing = platform::watch_sharing(move |who| _ = proxy.send_event(UserEvent::Sharing(who)));
        }
    }

    // Windows gives a window one swap chain at a time, so the old renderer goes before the new one is made.
    pub(crate) fn renew_renderer(&mut self) {
        crash::log("The graphics driver was reset; Nova draws with a new device");
        self.quick.reset();
        unsafe { std::mem::ManuallyDrop::drop(&mut self.renderer) };
        let mut tries = 0;
        let fresh = loop {
            match pollster::block_on(Renderer::new(self.window.clone(), &self.scene)) {
                Ok(r) => break r,
                Err(e) if tries == GPU_TRIES => {
                    self.shell.save_drafts(&self.ui);
                    no_gpu(&e)
                }
                Err(_) => std::thread::sleep(GPU_WAIT),
            }
            tries += 1;
        };
        self.renderer = std::mem::ManuallyDrop::new(fresh);
        self.shell.adapter = self.renderer.adapter.clone();
        self.ui.thumbs = Default::default();
        self.ui.media.forget();
        self.stale = true;
    }
}
