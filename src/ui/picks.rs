use super::*;

pub(super) const CLAUDE_MODELS: &Choices = &crate::config::CLAUDE_MODELS;
pub(super) static MODEL_LIST: std::sync::RwLock<&'static Choices> = std::sync::RwLock::new(CLAUDE_MODELS);

pub(super) fn models() -> &'static Choices {
    *MODEL_LIST.read().unwrap()
}

pub(super) static PLAN: std::sync::RwLock<(Option<String>, Option<String>)> = std::sync::RwLock::new((None, None));

/// The signed-in Claude and Codex plans, which lock the models they lack; true when either changed.
pub fn set_plan(claude: Option<String>, codex: Option<String>) -> bool {
    let mut kept = PLAN.write().unwrap();
    let plan = (claude, codex);
    *kept != plan && {
        *kept = plan;
        true
    }
}

/// Why the plan cannot use `model`, or None when it can or the plan is not known.
pub fn locked(model: &str) -> Option<String> {
    let kept = PLAN.read().unwrap();
    let (plan, whose) = match crate::agents::acp::provider(model) {
        None if crate::local::is(model) => return None,
        Some(_) if crate::make::is(model) => return crate::make::plan_lacks(kept.1.as_deref(), model).then(|| "Not on your ChatGPT Free plan".into()),
        None => (kept.0.as_deref()?, "Claude"),
        Some((p, _)) if p.id == "codex" => (kept.1.as_deref()?, "ChatGPT"),
        Some(_) => return None,
    };
    (!crate::config::plan_allows(Some(plan), model)).then(|| format!("Not on your {whose} {} plan", crate::config::plan_name(plan)))
}

pub fn set_models(list: Vec<(String, String)>) {
    if list.iter().map(|m| (m.0.as_str(), m.1.as_str())).eq(models().iter().copied()) {
        return;
    }
    let kept: Vec<(&'static str, &'static str)> = list.into_iter().map(|(name, id)| (&*name.leak(), &*id.leak())).collect();
    *MODEL_LIST.write().unwrap() = kept.leak();
}

pub(super) const EFFORTS: &Choices = &[("Low", "low"), ("Medium", "medium"), ("High", "high"), ("Extra high", "xhigh"), ("Max", "max")];
pub(super) const MODES: &Choices = &[("Auto", "auto"), ("Manual", "manual"), ("Accept edits", "acceptEdits"), ("Plan", "plan")];
pub(super) const MODE_ICONS: [&str; 5] = [BOLT, PERSIST, LEAF, super::super::FEATHER, BRANCH];

pub fn mode_icon(mode: &str) -> &'static str {
    crate::config::WORK_MODES.iter().position(|m| m.1 == mode).map_or("", |i| MODE_ICONS[i])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Folder,
    Model,
    Effort,
    Mode,
}

impl Pick {
    pub(super) fn makers(self) -> Option<usize> {
        self.choices().iter().position(|c| self == Pick::Model && crate::make::is(c.1))
    }

    pub(super) fn row(self, i: usize) -> usize {
        i + self.makers().is_some_and(|m| i >= m) as usize
    }

    pub(super) fn at(self, row: usize) -> usize {
        row - self.makers().is_some_and(|m| row > m) as usize
    }

    pub(super) fn choices(self) -> &'static Choices {
        match self {
            Pick::Model => models(),
            Pick::Effort => EFFORTS,
            _ => MODES,
        }
    }
}

/// The CLI reports Manual as `default`.
pub(super) fn mode_id(mode: &str) -> &str {
    if mode == "default" { "manual" } else { mode }
}

pub(super) fn label(choices: &[(&str, &str)], id: &str) -> String {
    choices.iter().find(|c| c.1 == id).map_or(id, |c| c.0).to_string()
}

pub fn new_agent(c: &Config) -> (String, String) {
    let place = c.folder.as_ref().filter(|f| f.file_name().is_some()).map_or("a scratch folder".into(), |f| privacy::dir(f));
    (format!("New agent in {place}"), format!("{} · {} · {}", label(models(), &c.model), label(EFFORTS, &c.effort), label(MODES, &c.mode)))
}

pub fn model_label(id: &str) -> String {
    // a model the plan hides still has its name on an old chat
    let named = |id: &str| if models().iter().any(|c| c.1 == id) { label(models(), id) } else { label(CLAUDE_MODELS, id) };
    if let Some(own) = crate::local::label(id).or_else(|| crate::make::label(id)).filter(|_| !models().iter().any(|c| c.1 == id)) {
        return own;
    }
    match id.strip_suffix("[1m]") {
        Some(base) => format!("{} 1M", named(base)),
        None => named(id),
    }
}

pub fn effort_label(id: &str) -> String {
    label(EFFORTS, id)
}

impl Shell {
    pub(super) fn setting(&self, what: Pick, target: Option<&Agent>) -> String {
        let c = &self.config;
        match (what, target) {
            (Pick::Model, Some(a)) => a.model.clone(),
            (Pick::Effort, Some(a)) => a.effort.clone().unwrap_or_default(),
            (Pick::Mode, Some(a)) => mode_id(&a.mode).into(),
            (Pick::Model, None) => c.model.clone(),
            (Pick::Effort, None) => c.effort.clone(),
            (Pick::Mode, None) => c.mode.clone(),
            (Pick::Folder, _) => String::new(),
        }
    }

    pub(super) fn choose(&mut self, what: Pick, value: &str, target: Option<&Agent>) -> Option<Action> {
        if let Some(a) = target {
            return Some(Action::Change(a.id.clone(), what, value.into()));
        }
        let c = &mut self.config;
        match what {
            Pick::Model => c.model = value.into(),
            Pick::Effort => c.effort = value.into(),
            Pick::Mode => c.mode = value.into(),
            Pick::Folder => return None,
        }
        c.save();
        None
    }
}
