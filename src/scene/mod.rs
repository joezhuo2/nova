pub mod camera;
pub mod fake;
pub mod galaxy;
pub mod live;
pub mod render;
pub mod strand;

use camera::Camera;
use glam::{Vec2, Vec3};
use strand::{POINTS, Strand};

const STARS: usize = 6000;
const FORK: f32 = 0.7;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn f32(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn unit_vec(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let a = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).sqrt();
        Vec3::new(r * a.cos(), r * a.sin(), z)
    }
}

pub fn srgb(hex: u32) -> Vec3 {
    let c = |s: u32| {
        let v = ((hex >> s) & 0xFF) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    Vec3::new(c(16), c(8), c(0))
}

pub struct Scene {
    pub camera: Camera,
    pub strands: Vec<Strand>,
    pub stars: Vec<[f32; 4]>,
    pub shown_stars: usize,
    pub blink: bool,
    pub time: f32,
    pub breath: f32,
    pub flare: f32,
    pub usage: f32,
    pub reduced: bool,
    rng: Rng,
}

impl Scene {
    pub fn new(fake_strands: usize, working: bool) -> Self {
        let mut rng = Rng::new(0x9E37_79B9_7F4A_7C15);
        let stars = (0..STARS)
            .map(|_| {
                let p = rng.unit_vec() * 600.0;
                [p.x, p.y, p.z, 0.12 + 0.88 * rng.f32().powi(4)]
            })
            .collect();
        let strands = fake::spawn(fake_strands, working, &mut rng);
        Scene { camera: Camera::new(), strands, stars, shown_stars: STARS / 2, blink: true, time: 0.0, breath: 0.0, flare: 0.0, usage: 0.0, reduced: false, rng }
    }

    pub fn update(&mut self, dt: f32, cursor_ray: Option<(Vec3, Vec3)>) {
        self.camera.update(dt);
        self.update_strands(dt, cursor_ray);
    }

    pub fn update_strands(&mut self, dt: f32, cursor_ray: Option<(Vec3, Vec3)>) {
        let drift = if self.reduced { 0.0 } else { dt };
        self.time += drift;
        let working = self.strands.iter().filter(|s| s.working).count().min(12) as f32;
        self.breath += drift * (0.6 + 0.15 * working);
        self.flare *= (-3.0 * dt).exp();
        fake::tick(&mut self.strands, dt, &mut self.rng);
        let zoom = self.camera.home_ratio();
        for i in 0..self.strands.len() {
            let me = &self.strands[i];
            let steady = me.forked.is_some_and(|(k, moves)| self.strands.get(k).is_some_and(|p| p.moves == moves && me.branch.as_ref().is_some_and(|b| b.0 == p.id)));
            if steady {
                let s = &mut self.strands[i];
                s.owed += dt;
                if !s.idle(cursor_ray, zoom) {
                    let (owed, carry) = (std::mem::take(&mut s.owed), s.carry);
                    s.step(owed, self.time, cursor_ray, carry);
                }
                continue;
            }
            let fork = me.branch.as_ref().and_then(|(parent, at)| {
                let last = me.fork.map(|f| f.0).filter(|&k| self.strands.get(k).is_some_and(|p| p.id == *parent));
                let k = last.or_else(|| self.strands.iter().position(|p| p.id == *parent))?;
                let p = &self.strands[k];
                let t = (at / p.length.max(1e-3)).min(FORK);
                Some((k, t, p.rest_at(t), (p.point_at(t + 0.02) - p.point_at(t - 0.02)).normalize_or_zero(), p.point_at(t) - p.rest_at(t)))
            });
            let parent_moves = fork.and_then(|f| Some((f.0, self.strands.get(f.0)?.moves)));
            let s = &mut self.strands[i];
            let was = s.fork;
            s.fork = fork.map(|(k, t, _, heading, _)| (k, t, heading));
            s.forked = parent_moves;
            let carry = fork.map_or(Vec3::ZERO, |f| f.4);
            if let Some((_, _, f, _, _)) = fork {
                let d = f - s.origin;
                s.pts.iter_mut().chain(&mut s.at_rest).for_each(|p| *p += d);
                s.origin = f;
                s.moves = s.moves.wrapping_add(1);
            }
            s.owed += dt;
            let still = (carry - s.carry).length_squared() < 1e-8 && was.map(|f| f.2) == s.fork.map(|f| f.2);
            if !(still && s.idle(cursor_ray, zoom)) {
                let owed = std::mem::take(&mut s.owed);
                s.step(owed, self.time, cursor_ray, carry);
            }
        }
    }

    pub fn pick(&self, cursor: Vec2, size: Vec2, radius: f32) -> Option<usize> {
        let mut best = (radius, None);
        let project = self.camera.projector(size);
        for (i, s) in self.strands.iter().enumerate() {
            let mut last: Option<Vec2> = None;
            for k in 0..POINTS {
                let p = project(s.at_rest[k]).map(|p| p.0);
                if let (Some(a), Some(b)) = (last, p) {
                    let ab: Vec2 = b - a;
                    let t = ((cursor - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                    let d = cursor.distance(a + ab * t);
                    if d < best.0 {
                        best = (d, Some(i));
                    }
                }
                last = p;
            }
        }
        best.1
    }

    pub fn tip_on_screen(&self, s: &Strand, size: Vec2) -> bool {
        self.camera.project(s.pts[POINTS - 1], size).is_some_and(|(p, _)| p.cmpge(Vec2::ZERO).all() && p.cmple(size).all())
    }

    pub fn animating(&self) -> bool {
        self.flare > 0.01 || !self.camera.settled() || self.strands.iter().any(Strand::animating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_finds_the_strand_under_the_cursor_only() {
        let mut scene = Scene::new(0, false);
        scene.strands.push(Strand::new(Vec3::X, 1.0, Vec3::ONE, 0.5));
        scene.strands.push(Strand::new(Vec3::NEG_X, 2.0, Vec3::ONE, 0.5));
        let size = Vec2::new(1280.0, 800.0);
        for i in 0..2 {
            let on = scene.camera.project(scene.strands[i].rest(30, 0.0), size).unwrap().0;
            assert_eq!(scene.pick(on + Vec2::new(2.0, 2.0), size, 9.0), Some(i));
        }
        assert_eq!(scene.pick(Vec2::new(5.0, 5.0), size, 9.0), None);
    }

    #[test]
    fn a_tip_past_the_window_edge_is_off_screen() {
        let scene = Scene::new(0, false);
        let mut s = Strand::new(Vec3::X, 1.0, Vec3::ONE, 0.5);
        let size = Vec2::new(1280.0, 800.0);
        assert!(scene.tip_on_screen(&s, size));
        s.pts[POINTS - 1] = Vec3::new(500.0, 0.0, 0.0);
        assert!(!scene.tip_on_screen(&s, size));
    }

    #[test]
    fn the_scene_moves_the_same_at_15_and_240_frames_a_second() {
        let run = |fps: f32| {
            let mut scene = Scene::new(6, false);
            (0..(3.0 * fps) as usize).for_each(|_| scene.update(1.0 / fps, None));
            (scene.time, scene.strands.iter().map(|s| s.pts[POINTS - 1]).collect::<Vec<_>>())
        };
        let ((slow, a), (fast, b)) = (run(15.0), run(240.0));
        assert!((slow - fast).abs() < 1e-3, "{slow} {fast}");
        assert!(a.iter().zip(&b).all(|(p, q)| p.distance(*q) < 0.05), "{a:?} {b:?}");
    }

    #[test]
    fn a_branch_leaves_from_its_parent() {
        let mut scene = Scene::new(0, false);
        let mut parent = Strand::new(Vec3::X, 1.0, Vec3::ONE, 0.5);
        parent.id = "p".into();
        let mut child = Strand::new(Vec3::Y, 2.0, Vec3::ONE, 0.0);
        child.branch = Some(("p".into(), parent.length * 0.5));
        scene.strands.extend([parent, child]);
        scene.update(0.016, None);
        let fork = scene.strands[0].point_at(0.5);
        assert!(scene.strands[1].origin.distance(fork) < 1e-3);
        assert!(scene.strands[1].rest(0, scene.time).distance(fork) < 1e-3);
    }

    #[test]
    fn a_branch_stays_on_the_lit_part_of_its_bent_parent() {
        let mut scene = Scene::new(0, false);
        let mut parent = Strand::new(Vec3::X, 1.0, Vec3::ONE, 0.5);
        parent.id = "p".into();
        let mut child = Strand::new(Vec3::Y, 2.0, Vec3::ONE, 0.0);
        child.branch = Some(("p".into(), parent.length));
        scene.strands.extend([parent, child]);
        let ray = (scene.strands[0].rest(POINTS * 2 / 3, 0.0) + Vec3::new(0.0, 0.05, 40.0), Vec3::NEG_Z);
        for _ in 0..90 {
            scene.update(1.0 / 60.0, Some(ray));
            let fork = scene.strands[0].point_at(FORK);
            assert!(scene.strands[1].pts[0].distance(fork) < 1e-3, "the child leaves its parent");
        }
        let (p, c) = (&scene.strands[0], &scene.strands[1]);
        let along = (p.point_at(FORK + 0.02) - p.point_at(FORK - 0.02)).normalize();
        assert!((c.rest(1, scene.time) - c.rest(0, scene.time)).normalize().dot(along) > 0.98, "the child leaves along its parent");
        assert!((c.rest(POINTS - 1, scene.time) - c.origin).normalize().dot(along) < 0.95, "then curves away");
        assert!(scene.strands[0].pts[POINTS * 2 / 3].distance(scene.strands[0].rest(POINTS * 2 / 3, scene.time)) > 0.5, "the parent bends");
    }
}
