use glam::Vec3;

pub const POINTS: usize = 48;
pub const ROOT_RADIUS: f32 = 0.35;
const OMEGA: f32 = 7.0;
const MIN_LEN: f32 = 3.0;
const MAX_LEN: f32 = 15.0;
const PULSE_SECONDS: f32 = 0.9;
const BRANCH_LENGTH: f32 = 0.45;
const LENS: f32 = 0.1;
const ROOT_HOLD: f32 = 0.3;

pub struct Strand {
    pub id: String,
    pub steps_seen: u32,
    pub branch: Option<(String, f32)>,
    pub fork: Option<(usize, f32, Vec3)>,
    pub alert: Option<Vec3>,
    pub fade: f32,
    pub origin: Vec3,
    pub dir: Vec3,
    pub n1: Vec3,
    n2: Vec3,
    pub seed: f32,
    pub color: Vec3,
    pub context: f32,
    pub length: f32,
    pub working: bool,
    pub pulse: Option<f32>,
    pub next_tool: f32,
    pub pts: [Vec3; POINTS],
    vel: [Vec3; POINTS],
    settling: bool,
    side: Vec3,
}

pub fn length_for(context: f32) -> f32 {
    MIN_LEN + (MAX_LEN - MIN_LEN) * context.clamp(0.0, 1.0)
}

impl Strand {
    pub fn new(dir: Vec3, seed: f32, color: Vec3, context: f32) -> Self {
        let dir = dir.normalize();
        let (n1, n2) = dir.any_orthonormal_pair();
        let mut s = Strand {
            id: String::new(),
            steps_seen: 0,
            branch: None,
            fork: None,
            alert: None,
            fade: 1.0,
            origin: dir * ROOT_RADIUS,
            dir,
            n1,
            n2,
            seed,
            color,
            context,
            length: length_for(context),
            working: false,
            pulse: None,
            next_tool: 0.0,
            pts: [Vec3::ZERO; POINTS],
            vel: [Vec3::ZERO; POINTS],
            settling: false,
            side: Vec3::ZERO,
        };
        for i in 0..POINTS {
            s.pts[i] = s.rest(i, 0.0);
        }
        s
    }

    pub fn rest(&self, i: usize, time: f32) -> Vec3 {
        let t = i as f32 / (POINTS - 1) as f32;
        let bend = |t: f32| self.n1 * (t * 2.0 + self.seed + time * 0.05).sin() + self.n2 * (t * 1.3 + self.seed * 1.7 + time * 0.04).cos();
        let p = self.origin + self.dir * (self.length * t) + bend(t) * (0.18 * self.length * t);
        match self.fork {
            Some((_, _, heading)) if heading != Vec3::ZERO => {
                let start = (self.dir + bend(0.0) * 0.18) * self.length;
                p + (heading * start.length() - start) * t * (1.0 - t).powi(4)
            }
            _ => p,
        }
    }

    pub fn step(&mut self, dt: f32, time: f32, ray: Option<(Vec3, Vec3)>) {
        let goal = length_for(self.context) * if self.branch.is_some() { BRANCH_LENGTH } else { 1.0 };
        self.length += (goal - self.length) * (1.0 - (-3.0 * dt).exp());
        let mut max_err = 0.0f32;
        let rest: [Vec3; POINTS] = std::array::from_fn(|i| self.rest(i, time));
        let lens = ray.filter(|_| self.branch.is_none()).map(|(o, d)| rest.map(|r| offset(r, o, d)));
        let near = lens.and_then(|l| l.into_iter().map(|(off, r)| (off, reach(off, r))).min_by(|a, b| a.1.total_cmp(&b.1)));
        if let Some((off, u)) = near.filter(|n| n.1 < 1.0) {
            if u > 0.1 || self.side == Vec3::ZERO {
                self.side = off.normalize_or_zero();
            }
        }
        for i in 0..POINTS {
            let bulge = lens.map_or(0.0, |l| 0.5 * l[i].1 * (1.0 - reach(l[i].0, l[i].1).powi(2)).max(0.0).powi(2));
            // the root stays on the nucleus (or the parent strand) however hard the cursor pushes
            let held = (i as f32 / (POINTS - 1) as f32 / ROOT_HOLD).min(1.0);
            let target = rest[i] + self.side * bulge * held * held * (3.0 - 2.0 * held);
            spring(&mut self.pts[i], &mut self.vel[i], target, OMEGA, dt);
            max_err = max_err.max((self.pts[i] - target).length());
        }
        self.settling = max_err > 0.05;
        if let Some(p) = self.pulse {
            let p = p + dt / PULSE_SECONDS;
            self.pulse = (p < 1.15).then_some(p);
        }
    }

    pub fn point_at(&self, t: f32) -> Vec3 {
        let f = t.clamp(0.0, 1.0) * (POINTS - 1) as f32;
        let i = (f as usize).min(POINTS - 2);
        self.pts[i].lerp(self.pts[i + 1], f - i as f32)
    }

    pub fn animating(&self) -> bool {
        self.working || self.pulse.is_some() || self.settling
    }
}

pub fn spring(x: &mut Vec3, v: &mut Vec3, target: Vec3, w: f32, dt: f32) {
    let off = *x - target;
    let c = *v + off * w;
    let e = (-w * dt).exp();
    *x = target + (off + c * dt) * e;
    *v = (*v - c * (w * dt)) * e;
}

fn offset(p: Vec3, origin: Vec3, dir: Vec3) -> (Vec3, f32) {
    let w = p - origin;
    let along = w.dot(dir);
    (w - dir * along, LENS * along)
}

fn reach(off: Vec3, radius: f32) -> f32 {
    if radius > 0.0 { off.length() / radius } else { f32::MAX }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_without_overshoot() {
        for dt in [1.0 / 240.0, 1.0 / 60.0, 1.0 / 20.0] {
            let (mut x, mut v) = (Vec3::X, Vec3::ZERO);
            for _ in 0..(3.0 / dt) as usize {
                spring(&mut x, &mut v, Vec3::ZERO, OMEGA, dt);
                assert!(x.x >= 0.0, "overshoot at dt {dt}: {}", x.x);
            }
            assert!(x.x < 1e-3, "not settled at dt {dt}: {}", x.x);
        }
    }

    #[test]
    fn spring_is_frame_rate_independent() {
        let run = |dt: f32| {
            let (mut x, mut v) = (Vec3::X, Vec3::ZERO);
            for _ in 0..(0.5 / dt).round() as usize {
                spring(&mut x, &mut v, Vec3::ZERO, OMEGA, dt);
            }
            x.x
        };
        assert!((run(1.0 / 30.0) - run(1.0 / 240.0)).abs() < 1e-4);
    }

    #[test]
    fn cursor_bends_the_strand_to_one_side_without_a_kink() {
        let mut s = Strand::new(Vec3::X, 0.0, Vec3::ONE, 0.5);
        let mid = s.rest(POINTS / 2, 0.0);
        let ray = (mid + Vec3::new(0.0, 0.05, 40.0), Vec3::NEG_Z);
        let bend = |s: &Strand| (1..POINTS - 1).map(|i| (s.pts[i - 1] - 2.0 * s.pts[i] + s.pts[i + 1]).length()).fold(0.0, f32::max);
        let straight = bend(&s);
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, Some(ray)));
        let moved = s.pts[POINTS / 2] - mid;
        assert!(moved.length() > 1.0 && moved.y < 0.0, "the strand leaves the cursor: {moved}");
        assert!(bend(&s) < straight + 0.08, "sharp bend: {} from {straight}", bend(&s));
        let behind = offset(Vec3::new(0.0, 0.0, 50.0), ray.0, ray.1);
        assert_eq!(reach(behind.0, behind.1), f32::MAX, "nothing behind the camera moves");
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, None));
        assert!((s.pts[POINTS / 2] - mid).length() < 0.01, "it springs back");
        let over_nucleus = (Vec3::new(0.02, 0.05, 40.0), Vec3::NEG_Z);
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, Some(over_nucleus)));
        assert!(s.pts[0].distance(s.rest(0, 0.0)) < 1e-3, "the root stays on the nucleus");
        assert!(s.pts[8].distance(s.rest(8, 0.0)) > 0.05, "the rest still bends");
        s.branch = Some(("p".into(), 1.0));
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, Some(ray)));
        assert!((s.pts[POINTS / 2] - s.rest(POINTS / 2, 0.0)).length() < 0.01, "a branch does not fold under the cursor");
    }
}
