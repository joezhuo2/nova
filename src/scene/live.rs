use super::strand::{Strand, length_for};
use super::{Rng, Scene, srgb};
use crate::agents::{Agent, Status, Store};
use glam::Vec3;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

const FADE_FLOOR: f32 = 0.1;

/// Most root strands in the scene; 0 means no limit.
static MAX_STRANDS: AtomicU32 = AtomicU32::new(0);

pub fn set_max_strands(n: u32) {
    MAX_STRANDS.store(n, Ordering::Relaxed);
}

/// The agents that get a strand: the `max` root agents that fade least, newest first on a tie, and their subagents.
fn shown(store: &Store, max: usize, now: SystemTime) -> HashSet<&str> {
    let mut roots: Vec<(usize, &Agent)> = store.agents.iter().enumerate().filter(|(_, a)| a.parent.is_none()).collect();
    if max > 0 && roots.len() > max {
        roots.sort_by(|(i, a), (j, b)| b.fade(now).total_cmp(&a.fade(now)).then(j.cmp(i)));
        roots.truncate(max);
    }
    let mut kept: HashSet<&str> = roots.iter().map(|(_, a)| a.id.as_str()).collect();
    for a in &store.agents {
        if a.parent.as_deref().is_some_and(|p| kept.contains(p)) {
            kept.insert(a.id.as_str());
        }
    }
    kept
}

fn hash_of<T: Hash + ?Sized>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

pub fn model_color(model: &str) -> Vec3 {
    let m = model.to_lowercase();
    srgb(if m.contains("fable") {
        0xFFD36B
    } else if m.contains("opus") {
        0xFF8A3C
    } else if m.contains("sonnet") {
        0x9CC4FF
    } else if m.contains("haiku") {
        0xEAF4FF
    } else {
        0x8A8F98
    })
}

fn token(c: [u8; 4]) -> Vec3 {
    srgb(u32::from_be_bytes([0, c[0], c[1], c[2]]))
}

pub fn folder_dir(folder: &Path) -> Vec3 {
    Rng::new(hash_of(folder)).unit_vec()
}

impl Scene {
    pub fn sync(&mut self, store: &Store) {
        let now = SystemTime::now();
        let kept = shown(store, MAX_STRANDS.load(Ordering::Relaxed) as usize, now);
        let agents: HashMap<&str, &Agent> = store.agents.iter().filter(|a| kept.contains(a.id.as_str())).map(|a| (a.id.as_str(), a)).collect();
        self.strands.retain(|s| s.id.is_empty() || agents.contains_key(s.id.as_str()));
        let have: HashSet<&str> = self.strands.iter().map(|s| s.id.as_str()).collect();
        let missing: Vec<&Agent> = store.agents.iter().filter(|a| kept.contains(a.id.as_str()) && !have.contains(a.id.as_str())).collect();
        for a in missing {
            let h = hash_of(a.id.as_str());
            let spread = Rng::new(h).unit_vec();
            let parent = a.parent.as_ref().and_then(|p| self.strands.iter().find(|s| s.id == *p));
            let (dir, branch) = match (&a.parent, parent) {
                (Some(id), Some(p)) => (p.dir + spread.reject_from_normalized(p.dir).normalize_or_zero() * 0.8, Some((id.clone(), agents.get(id.as_str()).map_or(p.length, |pa| length_for(pa.context_pct() / 100.0))))),
                (Some(_), None) => continue,
                (None, _) => (folder_dir(&a.folder) + spread * 0.35, None),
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
            let Some(a) = agents.get(s.id.as_str()) else { continue };
            s.color = model_color(&a.model);
            s.context = a.context_pct() / 100.0;
            s.working = a.status == Status::Working;
            s.fade = a.fade(now).max(FADE_FLOOR);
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
    fn model_colors() {
        assert_eq!(model_color("claude-FABLE-5-2"), srgb(0xFFD36B));
        assert_eq!(model_color("claude-opus-4"), srgb(0xFF8A3C));
        assert_eq!(model_color("claude-sonnet-5-5"), srgb(0x9CC4FF));
        assert_eq!(model_color("claude-haiku-4"), srgb(0xEAF4FF));
        assert_eq!(model_color("gpt"), srgb(0x8A8F98));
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
        assert_eq!(shown(&store, 0, now).len(), 4, "0 means no limit");
        let mut two: Vec<&str> = shown(&store, 2, now).into_iter().collect();
        two.sort();
        assert_eq!(two, ["b", "c", "child"]);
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

        store.apply("a", AgentEvent::Step(Step { tool: "Read".into(), arg: "x".into() }));
        scene.sync(&store);
        assert_eq!(scene.strands[0].pulse, Some(0.0));
        scene.strands[0].pulse = None;
        scene.sync(&store);
        assert!(scene.strands[0].pulse.is_none());

        store.apply("a", AgentEvent::Status(Status::Error));
        scene.sync(&store);
        assert_eq!(scene.strands[0].alert, Some(srgb(0xFF6E62)));
        assert!(scene.strands[0].fade > 0.99 && scene.strands[1].fade > 0.99);

        store.expire(SystemTime::now() + crate::agents::fade_time());
        scene.sync(&store);
        assert!(scene.strands.is_empty(), "expired agents lose their strands");
    }
}
