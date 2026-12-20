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
// a strand nothing touches only sways, so it is simulated about this often and not every frame
const QUIET_STEP: f32 = 0.1;

static TAGS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub struct Strand {
    pub id: String,
    /// Where the strand's agent sat in the store at the last sync: a hint, check the id.
    pub agent: usize,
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
    pub(super) at_rest: [Vec3; POINTS],
    pub(super) carry: Vec3,
    pub(super) owed: f32,
    quiet: bool,
    settling: bool,
    side: Vec3,
    pub(super) tag: u32,
    pub(super) moves: u32,
    pub(super) forked: Option<(usize, u32)>,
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
            agent: 0,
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
            at_rest: [Vec3::ZERO; POINTS],
            carry: Vec3::ZERO,
            owed: 0.0,
            quiet: false,
            settling: false,
            side: Vec3::ZERO,
            tag: TAGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            moves: 0,
            forked: None,
        };
        for i in 0..POINTS {
            s.pts[i] = s.rest(i, 0.0);
        }
        s.at_rest = s.pts;
        s
    }

    /// True when nothing acts on the strand, the cursor is not coming and its last step is recent enough to skip this frame.
    pub(super) fn idle(&self, ray: Option<(Vec3, Vec3)>, zoom: f32) -> bool {
        let coming = |(o, d)| self.at_rest.iter().step_by(POINTS / 4 - 1).any(|p| {
            let (off, radius) = offset(*p, o, d);
            reach(off, radius) < 1.5
        });
        // a skipped step shows as a jump that grows on screen as the camera comes closer, so close up they are skipped less
        self.quiet && self.owed < QUIET_STEP * zoom * zoom * (0.75 + 0.5 * (self.seed * 7.31).fract()) && !ray.is_some_and(coming)
    }

    fn curve(&self, time: f32) -> [Vec3; POINTS] {
        const STEP: f32 = 1.0 / (POINTS - 1) as f32;
        let ((ds1, dc1), (ds2, dc2)) = ((2.0 * STEP).sin_cos(), (1.3 * STEP).sin_cos());
        let (mut s1, mut c1) = (self.seed + time * 0.05).sin_cos();
        let (mut s2, mut c2) = (self.seed * 1.7 + time * 0.04).sin_cos();
        let pull = self.fork.map(|f| f.2).filter(|h| *h != Vec3::ZERO).map_or(Vec3::ZERO, |heading| {
            let start = (self.dir + (self.n1 * s1 + self.n2 * c2) * 0.18) * self.length;
            heading * start.length() - start
        });
        std::array::from_fn(|i| {
            let t = i as f32 * STEP;
            let p = self.origin + self.dir * (self.length * t) + (self.n1 * s1 + self.n2 * c2) * (0.18 * self.length * t) + pull * (t * (1.0 - t).powi(4));
            (s1, c1) = (s1 * dc1 + c1 * ds1, c1 * dc1 - s1 * ds1);
            (s2, c2) = (s2 * dc2 + c2 * ds2, c2 * dc2 - s2 * ds2);
            p
        })
    }

    pub fn goal(&self) -> Vec3 {
        self.origin + self.dir * length_for(self.context) * if self.branch.is_some() { BRANCH_LENGTH } else { 1.0 }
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

    /// `carry` is how far the parent's bend has moved the point this branch leaves from: the root follows it, the tip does not.
    pub fn step(&mut self, dt: f32, time: f32, ray: Option<(Vec3, Vec3)>, carry: Vec3) {
        let goal = length_for(self.context) * if self.branch.is_some() { BRANCH_LENGTH } else { 1.0 };
        self.length += (goal - self.length) * (1.0 - (-3.0 * dt).exp());
        let mut max_err = 0.0f32;
        let rest = self.curve(time);
        self.moves = self.moves.wrapping_add(1);
        let lens = ray.map(|(o, d)| rest.map(|r| offset(r, o, d)));
        let near = lens.and_then(|l| l.into_iter().map(|(off, r)| (off, reach(off, r))).min_by(|a, b| a.1.total_cmp(&b.1)));
        if let Some((off, u)) = near.filter(|n| n.1 < 1.0) {
            if u > 0.1 || self.side == Vec3::ZERO {
                self.side = off.normalize_or_zero();
            }
        }
        let moved = carry - self.carry;
        for i in 0..POINTS {
            let bulge = lens.map_or(0.0, |l| 0.5 * l[i].1 * (1.0 - reach(l[i].0, l[i].1).powi(2)).max(0.0).powi(2));
            // the root stays on the nucleus (or the parent strand) however hard the cursor pushes
            let held = (i as f32 / (POINTS - 1) as f32 / ROOT_HOLD).min(1.0);
            let free = held * held * (3.0 - 2.0 * held);
            let target = rest[i] + self.side * bulge * free + carry * (1.0 - free);
            self.pts[i] += moved * (1.0 - free);
            spring(&mut self.pts[i], &mut self.vel[i], target, OMEGA, dt);
            max_err = max_err.max((self.pts[i] - target).length());
        }
        (self.at_rest, self.carry) = (rest, carry);
        self.settling = max_err > 0.05;
        self.quiet = !self.settling && self.pulse.is_none() && near.is_none_or(|n| n.1 >= 1.0);
        if let Some(p) = self.pulse {
            let p = p + dt / PULSE_SECONDS;
            self.pulse = (p < 1.15).then_some(p);
        }
    }

    pub fn point_at(&self, t: f32) -> Vec3 {
        along(&self.pts, t)
    }

    /// `point_at` on the strand as it lies with no cursor near.
    pub(super) fn rest_at(&self, t: f32) -> Vec3 {
        along(&self.at_rest, t)
    }

    pub fn animating(&self) -> bool {
        self.working || self.pulse.is_some() || self.settling
    }
}

fn along(pts: &[Vec3; POINTS], t: f32) -> Vec3 {
    let f = t.clamp(0.0, 1.0) * (POINTS - 1) as f32;
    let i = (f as usize).min(POINTS - 2);
    pts[i].lerp(pts[i + 1], f - i as f32)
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
    fn the_whole_curve_matches_its_points() {
        let mut s = Strand::new(Vec3::new(0.3, -0.8, 0.5), 93.7, Vec3::ONE, 1.0);
        for fork in [None, Some((0, 0.5, Vec3::Y))] {
            s.fork = fork;
            let curve = s.curve(5000.0);
            assert!((0..POINTS).all(|i| curve[i].distance(s.rest(i, 5000.0)) < 2e-3));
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
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, Some(ray), Vec3::ZERO));
        let moved = s.pts[POINTS / 2] - mid;
        assert!(moved.length() > 1.0 && moved.y < 0.0, "the strand leaves the cursor: {moved}");
        assert!(bend(&s) < straight + 0.08, "sharp bend: {} from {straight}", bend(&s));
        let behind = offset(Vec3::new(0.0, 0.0, 50.0), ray.0, ray.1);
        assert_eq!(reach(behind.0, behind.1), f32::MAX, "nothing behind the camera moves");
        assert!(!s.idle(None, 1.0), "a bent strand is simulated every frame");
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, None, Vec3::ZERO));
        assert!((s.pts[POINTS / 2] - mid).length() < 0.01, "it springs back");
        assert!(s.idle(None, 1.0) && !s.idle(Some(ray), 1.0), "and then only sways until the cursor comes back");
        s.owed = QUIET_STEP * 0.3;
        assert!(s.idle(None, 1.0) && !s.idle(None, 8.0 / 34.0), "close up a quiet strand is simulated more often");
        let over_nucleus = (Vec3::new(0.02, 0.05, 40.0), Vec3::NEG_Z);
        (0..180).for_each(|_| s.step(1.0 / 60.0, 0.0, Some(over_nucleus), Vec3::ZERO));
        assert!(s.pts[0].distance(s.rest(0, 0.0)) < 1e-3, "the root stays on the nucleus");
        assert!(s.pts[8].distance(s.rest(8, 0.0)) > 0.05, "the rest still bends");
    }

    #[test]
    fn a_branch_bends_on_its_own_and_only_its_root_rides_the_parent() {
        let mut b = Strand::new(Vec3::X, 0.0, Vec3::ONE, 0.5);
        b.branch = Some(("p".into(), 1.0));
        (0..240).for_each(|_| b.step(1.0 / 60.0, 0.0, None, Vec3::ZERO));
        let (root, mid, tip) = (b.rest(0, 0.0), b.rest(POINTS / 2, 0.0), b.rest(POINTS - 1, 0.0));
        let ray = (mid + Vec3::new(0.0, 0.05, 40.0), Vec3::NEG_Z);
        (0..180).for_each(|_| b.step(1.0 / 60.0, 0.0, Some(ray), Vec3::ZERO));
        assert!((b.pts[POINTS / 2] - mid).length() > 0.5, "a branch bends under the cursor");
        assert!(b.pts[0].distance(root) < 1e-3, "and stays on its parent");
        (0..180).for_each(|_| b.step(1.0 / 60.0, 0.0, None, Vec3::ZERO));
        b.step(1.0 / 60.0, 0.0, None, Vec3::Y);
        assert!(b.pts[0].distance(root + Vec3::Y) < 1e-3, "the root follows the parent's bend at once");
        (0..180).for_each(|_| b.step(1.0 / 60.0, 0.0, None, Vec3::Y));
        assert!(b.pts[POINTS - 1].distance(tip) < 0.01, "the tip stays where it was: {}", b.pts[POINTS - 1].distance(tip));
    }
}
