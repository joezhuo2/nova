use super::*;
use crate::agents::share::{self, Roots, St, States, Survey};

#[derive(Default)]
pub(super) struct Hub {
    survey: Option<Survey>,
    at: f32,
    busy: bool,
    doing: HashSet<String>,
}

fn lock(hub: &Mutex<Hub>) -> std::sync::MutexGuard<'_, Hub> {
    hub.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) enum Act {
    Push,
    Replace,
    TakeBack,
}

pub(super) fn count(ui: &mut Ui, key: &str, states: &States) -> String {
    let has = states.iter().filter(|s| s.1.has()).count();
    ui.counted(&format!("shared:{key}"), [has as f64, states.len() as f64], |[has, all]| format!("in {has} of {all} CLIs"))
}

pub(super) fn detail(states: &States) -> String {
    states.iter().map(|(cli, st)| format!("{}: {}", share::name(cli), st.said())).collect::<Vec<_>>().join(". ")
}

pub(super) fn act(states: &States) -> Option<Act> {
    let any = |f: fn(&St) -> bool| states.iter().any(|s| f(&s.1));
    match () {
        _ if any(|s| *s == St::Missing) => Some(Act::Push),
        _ if any(|s| *s == St::Clash) => Some(Act::Replace),
        _ if any(|s| *s == St::Ours) => Some(Act::TakeBack),
        _ => None,
    }
}

impl Shell {
    pub(super) fn share_roots(&self) -> Option<Roots> {
        let skills = crate::agents::skills::dir(0, None, self.skills_root().as_deref())?;
        if cfg!(test) {
            let base = std::env::temp_dir().join(format!("nova-share-ui-{}", std::process::id()));
            let home = base.join("home");
            return Some(Roots { state: base.join("shared.json"), claude: home.join(".claude.json"), skills, home });
        }
        if self.repos.demo.is_some() {
            let home = crate::agents::demo::share_home()?;
            return Some(Roots { state: home.join("nova-shared.json"), claude: home.join(".claude.json"), skills, home });
        }
        let user = crate::agents::mcp::config_dir(&self.config.agent_env());
        let claude = crate::agents::settings::mcp_file(0, None, user.as_deref())?;
        Some(Roots { home: std::env::home_dir()?, state: crate::config::dir()?.join("shared.json"), claude, skills })
    }

    pub(super) fn share_survey(&mut self, time: f32) -> Option<(Survey, HashSet<String>)> {
        if !self.config.share || self.config.providers.is_empty() {
            return None;
        }
        let roots = self.share_roots()?;
        let mut h = lock(&self.share);
        if !h.busy && (h.survey.is_none() || time - h.at > 3.0 || h.at < self.ran_at) {
            (h.busy, h.at) = (true, time);
            let (hub, clis) = (self.share.clone(), self.config.providers.clone());
            let run = move || {
                let found = share::survey(&roots, &clis);
                let mut h = lock(&hub);
                (h.survey, h.busy) = (Some(found), false);
            };
            drop(h);
            if cfg!(test) { run() } else { _ = std::thread::spawn(run) }
            h = lock(&self.share);
        }
        Some((h.survey.clone()?, h.doing.clone()))
    }

    pub(super) fn share_job(&mut self, key: String, job: impl FnOnce(&Roots, &[String], &dyn Fn(&Path) -> bool) -> Result<String, String> + Send + 'static) {
        let Some(roots) = self.share_roots() else { return };
        let (hub, ran, clis, soft) = (self.share.clone(), self.ran.clone(), self.config.providers.clone(), self.repos.demo.is_some() || cfg!(test));
        lock(&hub).doing.insert(key.clone());
        let run = move || {
            let trash = move |p: &Path| if soft { std::fs::remove_dir_all(p).is_ok() } else { crate::platform::recycle(p) };
            let done = job(&roots, &clis, &trash);
            let mut h = lock(&hub);
            (h.at, h.survey) = (f32::MIN, Some(share::survey(&roots, &clis)));
            h.doing.remove(&key);
            ran.lock().unwrap_or_else(|e| e.into_inner()).push(done);
        };
        if cfg!(test) { run() } else { _ = std::thread::spawn(run) }
    }

    pub(super) fn share_mcp(&mut self, name: &str, push: bool) {
        let name = name.to_string();
        self.share_job(format!("mcp:{name}"), move |r, clis, _| if push { share::push_mcp(r, clis, &name) } else { share::take_back_mcp(r, &name) });
    }

    pub(super) fn share_skill(&mut self, name: &str, act: Act) {
        let name = name.to_string();
        self.share_job(format!("skill:{name}"), move |r, clis, trash| match act {
            Act::TakeBack => share::take_back_skill(r, &name, trash),
            a => share::push_skill(r, clis, &name, matches!(a, Act::Replace), trash),
        });
    }
}
