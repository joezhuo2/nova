use glam::camera::rh;
use glam::{Mat4, Vec2, Vec3};

const ORBIT: f32 = 0.0035;
const HOME: f32 = 34.0;
const BESIDE: f32 = std::f32::consts::FRAC_PI_3;
const FOV: f32 = std::f32::consts::FRAC_PI_4;

const RANGE: (f32, f32) = (8.0, 90.0);

pub struct Camera {
    yaw: f32,
    pitch: f32,
    dist: f32,
    centre: Vec3,
    target_yaw: f32,
    target_pitch: f32,
    target_dist: f32,
    target_centre: Vec3,
    pub range: (f32, f32),
    pub reach: f32,
}

pub struct Stand {
    yaw: f32,
    pitch: f32,
    dist: f32,
    centre: Vec3,
    range: (f32, f32),
    reach: f32,
}

impl Camera {
    pub fn new() -> Self {
        let (yaw, pitch, dist) = (0.6, 0.35, HOME);
        Camera { yaw, pitch, dist, centre: Vec3::ZERO, target_yaw: yaw, target_pitch: pitch, target_dist: dist, target_centre: Vec3::ZERO, range: RANGE, reach: 0.0 }
    }

    pub fn stand(&self) -> Stand {
        Stand { yaw: self.target_yaw, pitch: self.target_pitch, dist: self.target_dist, centre: self.target_centre, range: self.range, reach: self.reach }
    }

    pub fn take(&mut self, s: Stand, still: bool) {
        (self.target_yaw, self.target_pitch, self.target_dist, self.target_centre) = (s.yaw, s.pitch, s.dist, s.centre);
        (self.range, self.reach) = (s.range, s.reach);
        if still {
            self.arrive();
        }
    }

    pub fn look(&mut self, at: Vec3, dist: f32, still: bool) {
        (self.target_centre, self.target_dist) = (at, dist.clamp(self.range.0, self.range.1));
        if still {
            self.arrive();
        }
    }

    fn arrive(&mut self) {
        (self.yaw, self.pitch, self.dist, self.centre) = (self.target_yaw, self.target_pitch, self.target_dist, self.target_centre);
    }

    pub fn under(&self, cursor: Vec2, size: Vec2, depth: Option<f32>) -> Vec3 {
        let half = (FOV * 0.5).tan() * depth.unwrap_or(self.dist);
        let (x, y) = ((cursor.x / size.x * 2.0 - 1.0) * half * size.x / size.y, (1.0 - cursor.y / size.y * 2.0) * half);
        let view = self.view();
        let row = |i| view.row(i).truncate();
        self.eye() + row(0) * x + row(1) * y - row(2) * depth.unwrap_or(self.dist)
    }

    pub fn zoom_at(&mut self, steps: f32, at: Vec3) {
        let before = self.target_dist;
        self.zoom(steps);
        self.target_centre = (at + (self.target_centre - at) * (self.target_dist / before)).clamp_length_max(self.reach);
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.target_yaw -= dx * ORBIT;
        self.target_pitch = (self.target_pitch + dy * ORBIT).clamp(-1.45, 1.45);
    }

    pub fn zoom(&mut self, steps: f32) {
        self.target_dist = (self.target_dist * (-steps * 0.15).exp()).clamp(self.range.0, self.range.1);
    }

    pub fn face(&mut self, tip: Vec3, still: bool) {
        use std::f32::consts::{PI, TAU};
        let flat = Vec2::new(tip.x, tip.z).length();
        let turn = tip.x.atan2(tip.z) - BESIDE - self.yaw;
        self.target_yaw = self.yaw + (turn + PI).rem_euclid(TAU) - PI;
        self.target_pitch = (2.0 * tip.y).atan2(flat).clamp(-1.1, 1.1);
        self.target_dist = (tip.length() * 2.5).clamp(10.0, 60.0);
        if still {
            self.arrive();
        }
    }

    pub fn update(&mut self, dt: f32) {
        let k = 1.0 - (-4.5 * dt).exp();
        self.yaw += (self.target_yaw - self.yaw) * k;
        self.pitch += (self.target_pitch - self.pitch) * k;
        let k = 1.0 - (-3.5 * dt).exp();
        self.dist += (self.target_dist - self.dist) * k;
        self.centre += (self.target_centre - self.centre) * k;
        if self.settled() {
            self.arrive();
        }
    }

    pub fn settled(&self) -> bool {
        (self.target_yaw - self.yaw).abs() < 1e-4
            && (self.target_pitch - self.pitch).abs() < 1e-4
            && (self.target_dist - self.dist).abs() < 1e-3
            && self.target_centre.distance_squared(self.centre) < 1e-6
    }

    pub fn stamp(&self) -> u64 {
        let c = self.centre;
        [self.yaw, self.pitch, self.dist, c.x, c.y, c.z].iter().fold(7, |h: u64, v| (h ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01B3).rotate_left(23))
    }

    pub fn home_ratio(&self) -> f32 {
        (self.dist / HOME).min(1.0)
    }

    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        self.centre + Vec3::new(cp * sy, sp, cp * cy) * self.dist
    }

    pub fn view(&self) -> Mat4 {
        rh::view::look_at_mat4(self.eye(), self.centre, Vec3::Y)
    }

    pub fn project(&self, world: Vec3, size: Vec2) -> Option<(Vec2, f32)> {
        self.projector(size)(world)
    }

    /// `project` for many points: the matrix is built once.
    pub fn projector(&self, size: Vec2) -> impl Fn(Vec3) -> Option<(Vec2, f32)> + use<> {
        let m = self.view_proj(size.x / size.y);
        move |world| {
            let c = m * world.extend(1.0);
            (c.w > 0.01).then(|| (Vec2::new((c.x / c.w * 0.5 + 0.5) * size.x, (0.5 - c.y / c.w * 0.5) * size.y), c.w))
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        rh::proj::directx::perspective(FOV, aspect, 0.1, 2000.0) * self.view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_at_a_point_keeps_it_under_the_pointer_and_a_stand_comes_back() {
        let size = Vec2::new(1280.0, 800.0);
        let mut cam = Camera::new();
        (cam.range, cam.reach) = ((2.0, 200.0), 60.0);
        let home = cam.stand();
        let cursor = Vec2::new(900.0, 250.0);
        let at = cam.under(cursor, size, Some(30.0));
        assert!(cam.project(at, size).unwrap().0.distance(cursor) < 0.5);
        cam.zoom_at(6.0, at);
        for _ in 0..400 {
            cam.update(0.016);
            assert!(cam.project(at, size).unwrap().0.distance(cursor) < 2.0);
        }
        assert!(cam.settled());
        cam.look(Vec3::new(5.0, 1.0, -3.0), 0.1, true);
        assert!(cam.settled() && (cam.dist - 2.0).abs() < 1e-6);
        assert!(cam.project(Vec3::new(5.0, 1.0, -3.0), size).unwrap().0.distance(size * 0.5) < 0.5);
        cam.take(home, true);
        assert!(cam.centre == Vec3::ZERO && cam.dist == HOME && cam.range.1 == 200.0);
    }

    #[test]
    fn a_flight_ends_with_the_tip_on_screen_right_of_the_centre_by_the_short_way_round() {
        let size = Vec2::new(1280.0, 800.0);
        for k in 0..24 {
            let turn = k as f32 * 0.7;
            for (rise, long) in [(-0.8f32, 3.5f32), (0.0, 8.0), (0.6, 15.0)] {
                let tip = Vec3::new(rise.cos() * turn.sin(), rise.sin(), rise.cos() * turn.cos()) * long;
                let mut cam = Camera::new();
                cam.orbit(k as f32 * 900.0, 0.0);
                (0..400).for_each(|_| cam.update(0.016));
                let from = cam.yaw;
                cam.face(tip, false);
                assert!((cam.target_yaw - from).abs() <= std::f32::consts::PI + 0.001);
                (0..400).for_each(|_| cam.update(0.016));
                let (at, _) = cam.project(tip, size).unwrap();
                assert!(at.x > size.x * 0.6 && at.x < size.x * 0.95 && at.y > size.y * 0.1 && at.y < size.y * 0.9, "{turn} {rise} {long}: {at}");
            }
        }
    }
}
