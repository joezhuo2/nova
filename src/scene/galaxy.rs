use glam::Vec3;

const RISE: f32 = 7.0;
const BEAT: f32 = 1.4;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Dot {
    pub pos: [f32; 3],
    pub size: f32,
    pub color: [f32; 3],
    pub glow: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Link {
    pub from: [f32; 3],
    pub glow: f32,
    pub to: [f32; 3],
    pub width: f32,
}

#[derive(Default)]
pub struct Galaxy {
    pub dots: Vec<Dot>,
    pub links: Vec<Link>,
    pub shown: f32,
    pub stamp: u64,
    pub moving: bool,
    now: Vec<f32>,
    now_links: Vec<f32>,
}

impl Galaxy {
    pub fn load(&mut self, dots: Vec<Dot>, links: Vec<Link>) {
        (self.now, self.now_links) = (dots.iter().map(|d| d.glow).collect(), links.iter().map(|l| l.glow).collect());
        (self.dots, self.links) = (dots, links);
        self.stamp += 1;
    }

    pub fn update(&mut self, dt: f32, goals: &[f32], link_goals: &[f32], blinks: &[(usize, f32)]) {
        let k = 1.0 - (-RISE * dt).exp();
        let mut changed = false;
        let mut follow = |now: &mut f32, goal: f32, out: &mut f32| {
            *now = if (goal - *now).abs() < 0.004 { goal } else { *now + (goal - *now) * k };
            if *out != *now {
                (*out, changed) = (*now, true);
            }
        };
        self.now.iter_mut().zip(goals).zip(&mut self.dots).for_each(|((n, g), d)| follow(n, *g, &mut d.glow));
        self.now_links.iter_mut().zip(link_goals).zip(&mut self.links).for_each(|((n, g), l)| follow(n, *g, &mut l.glow));
        for &(i, extra) in blinks {
            if let Some(d) = self.dots.get_mut(i).filter(|_| extra > 0.0) {
                (d.glow, changed) = (d.glow.max(0.35) * (1.0 + extra), true);
            }
        }
        self.moving = changed;
        self.stamp += changed as u64;
    }

    pub fn full(&self) -> bool {
        self.shown >= 1.0
    }

    pub fn resting(&self) -> bool {
        self.full() && !self.moving
    }
}

pub fn blink(age: f32, long: f32, still: bool) -> f32 {
    if age >= long {
        return 0.0;
    }
    if still {
        return 1.2;
    }
    let ends = (age / 0.15).min(1.0) * ((long - age) / 0.6).min(1.0);
    ends * 2.4 * (0.5 - 0.5 * (age * BEAT * std::f32::consts::TAU).cos())
}

pub fn point(p: Vec3) -> [f32; 3] {
    p.to_array()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glow_eases_to_its_goal_and_then_nothing_changes() {
        let mut g = Galaxy { shown: 1.0, ..Galaxy::default() };
        g.load(vec![Dot { pos: [0.0; 3], size: 0.1, color: [1.0; 3], glow: 0.0 }; 3], Vec::new());
        g.update(0.016, &[1.0, 0.0, 0.5], &[], &[]);
        assert!(g.moving && g.dots[0].glow > 0.0 && g.dots[0].glow < 0.5 && g.dots[1].glow == 0.0);
        (0..200).for_each(|_| g.update(0.016, &[1.0, 0.0, 0.5], &[], &[]));
        let stamp = g.stamp;
        g.update(0.016, &[1.0, 0.0, 0.5], &[], &[]);
        assert!(g.resting() && g.stamp == stamp && g.dots[2].glow == 0.5);
        g.update(0.016, &[1.0, 0.0, 0.5], &[], &[(1, 1.0)]);
        assert!(g.dots[1].glow > 0.5 && !g.resting(), "a blink lights a dim star");
        g.update(0.016, &[1.0, 0.0, 0.5], &[], &[(1, 0.0)]);
        g.update(0.016, &[1.0, 0.0, 0.5], &[], &[]);
        assert!(g.dots[1].glow == 0.0 && g.resting());
    }

    #[test]
    fn a_blink_starts_and_ends_dark_and_is_steady_with_less_motion() {
        assert_eq!((blink(0.0, 4.0, false), blink(4.0, 4.0, false)), (0.0, 0.0));
        let all: Vec<f32> = (0..400).map(|i| blink(i as f32 * 0.01, 4.0, false)).collect();
        assert!(all.iter().any(|b| *b > 2.0) && all[80..320].iter().any(|b| *b < 0.1));
        assert!((0..399).all(|i| blink(i as f32 * 0.01, 4.0, true) == 1.2));
    }
}
