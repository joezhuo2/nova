use glam::Vec3;

pub const POINTS: usize = 48;
pub const ROOT_RADIUS: f32 = 0.35;
const OMEGA: f32 = 7.0;
const MIN_LEN: f32 = 3.0;
const MAX_LEN: f32 = 15.0;
const PULSE_SECONDS: f32 = 0.9;
const BRANCH_LENGTH: f32 = 0.45;

pub struct Strand {
    pub id: String,
    pub steps_seen: u32,
    pub branch: Option<(String, f32)>,
    pub alert: Option<Vec3>,
    pub fade: f32,
    pub origin: Vec3,
    pub dir: Vec3,
    n1: Vec3,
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
        };
        for i in 0..POINTS {
            s.pts[i] = s.rest(i, 0.0);
        }
        s
    }

    pub fn rest(&self, i: usize, time: f32) -> Vec3 {
        let t = i as f32 / (POINTS - 1) as f32;
        let bend = self.n1 * (t * 2.0 + self.seed + time * 0.05).sin()
            + self.n2 * (t * 1.3 + self.seed * 1.7 + time * 0.04).cos();
        self.origin + self.dir * (self.length * t) + bend * (0.18 * self.length * t)
    }

    pub fn step(&mut self, dt: f32, time: f32, ray: Option<(Vec3, Vec3)>) {
        let goal = length_for(self.context) * if self.branch.is_some() { BRANCH_LENGTH } else { 1.0 };
        self.length += (goal - self.length) * (1.0 - (-3.0 * dt).exp());
        let mut max_err = 0.0f32;
        for i in 0..POINTS {
            let r = self.rest(i, time);
            let target = r + ray.map_or(Vec3::ZERO, |(o, d)| push(r, o, d));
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

pub fn push(p: Vec3, origin: Vec3, dir: Vec3) -> Vec3 {
    let w = p - origin;
    let along = w.dot(dir);
    if along <= 0.0 {
        return Vec3::ZERO;
    }
    let off = w - dir * along;
    let d = off.length();
    let radius = 0.07 * along;
    if d >= radius || d < 1e-6 {
        return Vec3::ZERO;
    }
    off / d * (0.5 * (radius - d) * (radius - d) / radius)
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
    fn push_moves_points_away_from_ray_and_keeps_order() {
        let (o, d) = (Vec3::new(0.0, 0.0, 40.0), Vec3::NEG_Z);
        assert_eq!(push(Vec3::new(5.0, 0.0, 0.0), o, d), Vec3::ZERO);
        assert_eq!(push(Vec3::new(0.0, 0.0, 50.0), o, d), Vec3::ZERO);
        let mut last = 0.0;
        for k in 1..28 {
            let p = Vec3::new(k as f32 * 0.1, 0.0, 0.0);
            let moved = p + push(p, o, d);
            assert!(moved.x > p.x);
            assert!(moved.x >= last, "push folds points over at {k}");
            last = moved.x;
        }
    }
}
