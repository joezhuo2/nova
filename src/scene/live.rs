use super::strand::{Strand, length_for};
use super::{Rng, Scene, srgb};
use crate::agents::{Agent, Status, Store};
use glam::Vec3;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

const FADE_FLOOR: f32 = 0.1;

/// Most root strands in the scene; 0 means no limit.
static MAX_STRANDS: AtomicU32 = AtomicU32::new(0);

pub fn set_max_strands(n: u32) {
    MAX_STRANDS.store(n, Ordering::Relaxed);
}

static HIDDEN: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn set_hidden(ids: Vec<String>) {
    *HIDDEN.write().unwrap() = ids;
}

/// The agents that get a strand, at most `max` counting subagents: agents that need permission or failed always,
/// then the root agents that fade least, newest first on a tie, each followed by its subagents.
fn shown<'a>(store: &'a Store, max: usize, now: SystemTime, hidden: &[String]) -> HashSet<&'a str> {
    let urgent = |a: &Agent| matches!(a.status, Status::NeedsPermission | Status::Error);
    let led: HashSet<&str> = store.agents.iter().filter(|a| a.busy()).filter_map(|a| store.branch_of(a)).collect();
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut roots = Vec::new();
    for (i, a) in store.agents.iter().enumerate() {
        match store.branch_of(a) {
            Some(p) => children.entry(p).or_default().push(&a.id),
            None if hidden.contains(&a.id) && !urgent(a) => {}
            None if store.fade(a, now) <= 0.0 && !led.contains(a.id.as_str()) && !urgent(a) => {}
            None => roots.push((urgent(a) || store.pinned.contains(&a.id), store.fade(a, now), i, a.id.as_str())),
        }
    }
    roots.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(b.2.cmp(&a.2)));
    let mut kept = HashSet::new();
    for (urgent, _, _, root) in roots {
        if max != 0 && kept.len() >= max && !urgent {
            break;
        }
        let mut family = vec![root];
        while let Some(id) = family.pop().filter(|id| *id == root || max == 0 || kept.len() < max) {
            kept.insert(id);
            family.extend(children.get(id).into_iter().flatten().rev());
        }
    }
    kept
}

fn hash_of<T: Hash + ?Sized>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

const FAMILIES: [(&str, u32); 5] = [("fable", 0xFFD36B), ("opus", 0xFF8A3C), ("sonnet", 0x9CC4FF), ("haiku", 0xEAF4FF), ("other", 0x8A8F98)];

static CHOSEN: RwLock<BTreeMap<String, u32>> = RwLock::new(BTreeMap::new());

pub fn set_model_colors(chosen: &BTreeMap<String, u32>) {
    *CHOSEN.write().unwrap() = chosen.clone();
}

fn family(model: &str) -> (&'static str, u32) {
    *FAMILIES[..4].iter().find(|f| model.contains(f.0) && !crate::local::is(model)).unwrap_or(&FAMILIES[4])
}

pub fn family_rgb(model: &str) -> u32 {
    family(&model.to_lowercase()).1
}

pub fn model_rgb(model: &str) -> u32 {
    let m = model.to_lowercase();
    let m = m.trim_end_matches("[1m]");
    let chosen = CHOSEN.read().unwrap();
    chosen.get(m).or(chosen.get(family(m).0)).copied().unwrap_or(family(m).1)
}

pub fn model_color(model: &str) -> Vec3 {
    srgb(model_rgb(model))
}

fn token(c: [u8; 4]) -> Vec3 {
    srgb(u32::from_be_bytes([0, c[0], c[1], c[2]]))
}

pub fn folder_dir(folder: &Path) -> Vec3 {
    Rng::new(hash_of(folder)).unit_vec()
}

impl Scene {
    pub fn sleep(&mut self, asleep: bool, store: &Store) {
        self.asleep = asleep;
        if !asleep && std::mem::take(&mut self.missed) {
            self.sync(store);
        }
    }

    pub fn sync(&mut self, store: &Store) {
        self.missed = self.asleep;
        if self.asleep {
            return;
        }
        self.sync_within(store, MAX_STRANDS.load(Ordering::Relaxed) as usize);
    }

    fn sync_within(&mut self, store: &Store, max: usize) {
        let now = SystemTime::now();
        let kept = shown(store, max, now, &HIDDEN.read().unwrap());
        let agents: HashMap<&str, (usize, &Agent)> = store.agents.iter().enumerate().filter(|(_, a)| kept.contains(a.id.as_str())).map(|(i, a)| (a.id.as_str(), (i, a))).collect();
        self.strands.retain(|s| s.id.is_empty() || (agents.contains_key(s.id.as_str()) && s.branch.as_ref().is_none_or(|b| agents.contains_key(b.0.as_str()))));
        let have: HashSet<&str> = self.strands.iter().map(|s| s.id.as_str()).collect();
        let missing: Vec<&Agent> = store.agents.iter().filter(|a| kept.contains(a.id.as_str()) && !have.contains(a.id.as_str())).collect();
        for a in missing {
            let h = hash_of(a.id.as_str());
            let spread = Rng::new(h).unit_vec();
            let lead = store.branch_of(a);
            let parent = lead.and_then(|p| self.strands.iter().find(|s| s.id == p));
            let (dir, branch) = match (lead, parent) {
                (Some(id), Some(p)) => (p.dir + spread.reject_from_normalized(p.dir).normalize_or_zero() * 0.8, Some((id.to_string(), agents.get(id).map_or(p.length, |pa| length_for(pa.1.context_pct() / 100.0))))),
                (Some(_), None) => continue,
                (None, _) => (folder_dir(&a.home) + spread * 0.35, None),
            };
            let mut s = Strand::new(dir, (h % 10_000) as f32 / 100.0, model_color(&a.model), 0.0);
            s.id = a.id.clone();
            s.length = 0.0;
            if branch.is_none() {
                self.flare = 1.0;
            }
            s.branch = branch;
            self.strands.push(s);
        }
        for s in &mut self.strands {
            let Some(&(at, a)) = agents.get(s.id.as_str()) else { continue };
            s.agent = at;
            s.color = model_color(&a.model);
            s.context = a.context_pct() / 100.0;
            s.working = a.status == Status::Working;
            s.fade = store.fade(a, now).max(FADE_FLOOR);
            s.alert = match a.status {
                Status::NeedsPermission => Some(token(crate::ui::AMBER)),
                Status::Error => Some(token(crate::ui::RED)),
                _ => None,
            };
            if a.steps_total > s.steps_seen {
                s.pulse = Some(0.0);
                s.steps_seen = a.steps_total;
            }
        }
        self.usage = store.usage.map_or(0.0, |u| u.five_hour.used as f32).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Source, Step};

    #[test]
    fn a_hidden_scene_catches_up_when_it_shows_again() {
        let (mut scene, mut store) = (Scene::new(0, false), Store::default());
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
        scene.sleep(true, &store);
        scene.sync(&store);
        assert!(scene.strands.is_empty());
        scene.sleep(false, &store);
        assert_eq!(scene.strands.len(), 1);
    }

    #[test]
    fn model_colors() {
        assert_eq!(model_color("claude-FABLE-5-2"), srgb(0xFFD36B));
        assert_eq!(model_color("claude-opus-4"), srgb(0xFF8A3C));
        assert_eq!(model_color("claude-sonnet-5-5"), srgb(0x9CC4FF));
        assert_eq!(model_color("claude-haiku-4"), srgb(0xEAF4FF));
        assert_eq!(model_color("gpt"), srgb(0x8A8F98));
        set_model_colors(&BTreeMap::from([("haiku".to_string(), 0x7FE3C4), ("claude-haiku-5-5".to_string(), 0xB69CFF), ("other".to_string(), 0xFF8FC7)]));
        assert_eq!((model_color("claude-haiku-4"), model_rgb("Claude-Haiku-5-5")), (srgb(0x7FE3C4), 0xB69CFF), "a model's own colour comes before its family's");
        assert_eq!((model_rgb("claude-haiku-5-5[1m]"), model_rgb("codex:gpt-6-luna"), family_rgb("kiro:claude-opus-5.5")), (0xB69CFF, 0xFF8FC7, 0xFF8A3C));
        assert_eq!(family_rgb("local:Ollama/opus-distill"), 0x8A8F98, "a model of your own is no Claude model, whatever its name");
        set_model_colors(&BTreeMap::new());
        assert_eq!(model_color("claude-haiku-4"), srgb(0xEAF4FF), "and goes back to the default");
    }

    #[test]
    fn folder_dir_is_stable_unit_and_distinct() {
        let a = folder_dir(Path::new("C:\\work"));
        assert!((a.length() - 1.0).abs() < 1e-4);
        assert_eq!(a, folder_dir(Path::new("C:\\work")));
        assert_ne!(a, folder_dir(Path::new("C:\\other")));
    }

    #[test]
    fn a_strand_limit_keeps_the_newest_roots_and_their_subagents() {
        let mut store = Store::default();
        for id in ["a", "b", "c"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        }
        store.apply("c", AgentEvent::Subagent { id: "child".into(), title: "t".into(), model: None });
        let now = SystemTime::now();
        assert_eq!(shown(&store, 0, now, &[]).len(), 4, "0 means no limit");
        assert_eq!(shown(&store, 0, now, &["c".into()]).len(), 2, "an archived session and its subagents get no strand");
        let sorted = |store: &Store, max| {
            let mut v: Vec<String> = shown(store, max, now, &[]).into_iter().map(String::from).collect();
            v.sort();
            v
        };
        assert_eq!(sorted(&store, 2), ["c", "child"], "subagents count towards the limit");
        assert_eq!(sorted(&store, 3), ["b", "c", "child"]);
        store.pinned = vec!["a".into()];
        assert_eq!(sorted(&store, 1), ["a"], "a pinned chat keeps its strand past the limit");
        store.pinned.clear();
        store.apply("a", AgentEvent::Status(Status::Error));
        assert_eq!(sorted(&store, 1), ["a"], "an agent in error is never hidden");
        store.apply("b", AgentEvent::Permission(Some(crate::agents::Permission { request_id: "r".into(), tool: "Bash".into(), description: String::new(), input: serde_json::Value::Null, tool_use: String::new(), suggestions: Default::default() })));
        assert_eq!(sorted(&store, 1), ["a", "b"], "nor one that needs permission, even past the limit");
        assert_eq!(shown(&store, 0, now, &["a".into(), "b".into()]).len(), 4, "archiving does not hide them either");
    }

    #[test]
    fn lowering_the_limit_stops_strands_that_are_still_growing() {
        let mut store = Store::default();
        for id in ["a", "b", "c", "d"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Subagent { id: format!("{id}-sub"), title: "t".into(), model: None });
        }
        let mut scene = Scene::new(0, false);
        scene.sync_within(&store, 0);
        scene.update(0.05, None);
        assert_eq!(scene.strands.len(), 8);
        assert!(scene.strands.iter().all(|s| s.length < 1.0), "all still drawing in");
        scene.sync_within(&store, 3);
        assert_eq!(scene.strands.len(), 3);
        for _ in 0..60 {
            scene.update(0.05, None);
            scene.sync_within(&store, 3);
        }
        assert_eq!(scene.strands.len(), 3, "none draw back in past the limit");
    }

    #[test]
    fn an_ultracode_worker_branches_off_its_lead_until_the_lead_goes() {
        let mut store = Store::default();
        for (id, model) in [("lead", "claude-opus-4"), ("w", "claude-sonnet-4")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: model.into(), mode: "auto".into() });
        }
        store.leads.insert("w".into(), "lead".into());
        let mut scene = Scene::new(0, false);
        scene.sync(&store);
        let w = scene.strands.iter().find(|s| s.id == "w").unwrap();
        assert_eq!((w.branch.as_ref().map(|b| b.0.as_str()), w.color), (Some("lead"), srgb(0x9CC4FF)), "in its own model's colour");
        store.agents.retain(|a| a.id != "lead");
        scene.sync(&store);
        assert!(scene.strands.iter().find(|s| s.id == "w").is_some_and(|s| s.branch.is_none()), "a root of its own once the lead has gone");
    }

    #[test]
    fn sync_creates_one_strand_and_pulses_on_steps() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-4".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "t".into(), model: None });
        let mut scene = Scene::new(0, false);
        scene.sync(&store);
        assert_eq!(scene.strands.len(), 2);
        assert_eq!(scene.strands[0].id, "a");
        assert_eq!(scene.strands[1].branch.as_ref().map(|b| b.0.as_str()), Some("a"));
        assert!(scene.strands[1].branch.as_ref().is_some_and(|b| b.1 >= length_for(0.0)), "a subagent synced with its parent does not fork at the nucleus");
        assert!(scene.strands[0].branch.is_none());
        assert_eq!(scene.strands[0].color, srgb(0xFF8A3C));
        assert_eq!(scene.flare, 1.0);
        assert!(scene.strands[0].pulse.is_none());

        scene.flare = 0.0;
        scene.sync(&store);
        assert_eq!((scene.strands.len(), scene.flare), (2, 0.0));

        store.apply("a", AgentEvent::Step(Step { tool: "Read".into(), arg: "x".into(), ..Default::default() }));
        scene.sync(&store);
        assert_eq!(scene.strands[0].pulse, Some(0.0));
        scene.strands[0].pulse = None;
        scene.sync(&store);
        assert!(scene.strands[0].pulse.is_none());

        store.apply("a", AgentEvent::Status(Status::Error));
        scene.sync(&store);
        assert_eq!(scene.strands[0].alert, Some(srgb(0xFF6E62)));
        assert!(scene.strands[0].fade > 0.99 && scene.strands[1].fade > 0.99);

        let late = SystemTime::now() + crate::agents::fade_time() * 2;
        store.apply("idle", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
        assert!(shown(&store, 0, SystemTime::now(), &[]).contains("idle") && !shown(&store, 0, late, &[]).contains("idle"), "a waiting chat loses its strand");
        store.apply("idle", AgentEvent::Subagent { id: "kid".into(), title: "t".into(), model: None });
        assert!(shown(&store, 0, late, &[]).contains("idle"), "but not while its subagent works");
        store.agents.retain(|a| a.id != "idle" && a.id != "kid");
        store.expire(SystemTime::now() + crate::agents::fade_time());
        scene.sync(&store);
        assert!(scene.strands.is_empty(), "expired agents lose their strands");
    }
}
