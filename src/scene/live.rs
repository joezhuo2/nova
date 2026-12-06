#![allow(dead_code)]
use super::strand::Strand;
use super::{Rng, Scene, srgb};
use crate::agents::{Status, Store};
use glam::Vec3;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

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

pub fn folder_dir(folder: &Path) -> Vec3 {
    Rng::new(hash_of(folder)).unit_vec()
}

impl Scene {
    pub fn sync(&mut self, store: &crate::agents::Store) {
        for a in store.agents.iter().filter(|a| a.parent.is_none()) {
            if !self.strands.iter().any(|s| s.id == a.id) {
                let h = hash_of(a.id.as_str());
                let dir = folder_dir(&a.folder) + Rng::new(h).unit_vec() * 0.35;
                let mut s = Strand::new(dir, (h % 10_000) as f32 / 100.0, model_color(&a.model), 0.0);
                s.id = a.id.clone();
                s.length = 0.0;
                self.strands.push(s);
                self.flare = 1.0;
            }
            if let Some(s) = self.strands.iter_mut().find(|s| s.id == a.id) {
                s.color = model_color(&a.model);
                s.context = a.context_pct() / 100.0;
                s.working = a.status == Status::Working;
                if a.steps_total > s.steps_seen {
                    s.pulse = Some(0.0);
                    s.steps_seen = a.steps_total;
                }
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
    fn sync_creates_one_strand_and_pulses_on_steps() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-4".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "t".into(), model: None });
        let mut scene = Scene::new(0, false);
        scene.sync(&store);
        assert_eq!(scene.strands.len(), 1);
        assert_eq!(scene.strands[0].id, "a");
        assert_eq!(scene.strands[0].color, srgb(0xFF8A3C));
        assert_eq!(scene.flare, 1.0);
        assert!(scene.strands[0].pulse.is_none());

        scene.flare = 0.0;
        scene.sync(&store);
        assert_eq!((scene.strands.len(), scene.flare), (1, 0.0));

        store.apply("a", AgentEvent::Step(Step { tool: "Read".into(), arg: "x".into() }));
        scene.sync(&store);
        assert_eq!(scene.strands[0].pulse, Some(0.0));
        scene.strands[0].pulse = None;
        scene.sync(&store);
        assert!(scene.strands[0].pulse.is_none());
    }
}
