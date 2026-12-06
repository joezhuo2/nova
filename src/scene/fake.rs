use super::{Rng, srgb};
use super::strand::Strand;
use glam::Vec3;

const MODELS: [u32; 4] = [0xFFD36B, 0xFF8A3C, 0x9CC4FF, 0xEAF4FF];
const FOLDERS: usize = 5;

pub fn spawn(n: usize, working: bool, rng: &mut Rng) -> Vec<Strand> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    let folders: Vec<Vec3> = (0..FOLDERS)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / FOLDERS as f32;
            let r = (1.0 - y * y).sqrt();
            let a = golden * i as f32 + 0.4;
            Vec3::new(r * a.cos(), y, r * a.sin())
        })
        .collect();
    (0..n)
        .map(|_| {
            let folder = folders[rng.below(FOLDERS)];
            let dir = folder + rng.unit_vec() * 0.35;
            let color = srgb(MODELS[rng.below(MODELS.len())]);
            let mut s = Strand::new(dir, rng.range(0.0, 100.0), color, rng.range(0.05, 0.9));
            s.working = working && rng.f32() < 0.6;
            s.next_tool = rng.range(0.2, 2.5);
            s
        })
        .collect()
}

pub fn tick(strands: &mut [Strand], dt: f32, rng: &mut Rng) {
    for s in strands.iter_mut().filter(|s| s.id.is_empty() && s.working) {
        s.next_tool -= dt;
        if s.next_tool <= 0.0 {
            s.pulse = Some(0.0);
            s.next_tool = rng.range(0.6, 3.5);
            s.context = (s.context + rng.range(0.005, 0.02)).min(1.0);
        }
    }
}
