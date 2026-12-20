use glam::camera::rh;
use glam::{Mat4, Vec2, Vec3};

const ORBIT: f32 = 0.0035;
const HOME: f32 = 34.0;
const BESIDE: f32 = std::f32::consts::FRAC_PI_3;

pub struct Camera {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target_yaw: f32,
    target_pitch: f32,
    target_dist: f32,
}

impl Camera {
    pub fn new() -> Self {
        let (yaw, pitch, dist) = (0.6, 0.35, HOME);
        Camera { yaw, pitch, dist, target_yaw: yaw, target_pitch: pitch, target_dist: dist }
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.target_yaw -= dx * ORBIT;
        self.target_pitch = (self.target_pitch + dy * ORBIT).clamp(-1.45, 1.45);
    }

    pub fn zoom(&mut self, steps: f32) {
        self.target_dist = (self.target_dist * (-steps * 0.15).exp()).clamp(8.0, 90.0);
    }

    pub fn face(&mut self, tip: Vec3, still: bool) {
        use std::f32::consts::{PI, TAU};
        let flat = Vec2::new(tip.x, tip.z).length();
        let turn = tip.x.atan2(tip.z) - BESIDE - self.yaw;
        self.target_yaw = self.yaw + (turn + PI).rem_euclid(TAU) - PI;
        self.target_pitch = (2.0 * tip.y).atan2(flat).clamp(-1.1, 1.1);
        self.target_dist = (tip.length() * 2.5).clamp(10.0, 60.0);
        if still {
            (self.yaw, self.pitch, self.dist) = (self.target_yaw, self.target_pitch, self.target_dist);
        }
    }

    pub fn update(&mut self, dt: f32) {
        let k = 1.0 - (-4.5 * dt).exp();
        self.yaw += (self.target_yaw - self.yaw) * k;
        self.pitch += (self.target_pitch - self.pitch) * k;
        self.dist += (self.target_dist - self.dist) * (1.0 - (-3.5 * dt).exp());
    }

    pub fn settled(&self) -> bool {
        (self.target_yaw - self.yaw).abs() < 1e-4
            && (self.target_pitch - self.pitch).abs() < 1e-4
            && (self.target_dist - self.dist).abs() < 1e-3
    }

    pub fn home_ratio(&self) -> f32 {
        (self.dist / HOME).min(1.0)
    }

    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cp * sy, sp, cp * cy) * self.dist
    }

    pub fn view(&self) -> Mat4 {
        rh::view::look_at_mat4(self.eye(), Vec3::ZERO, Vec3::Y)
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
        rh::proj::directx::perspective(45f32.to_radians(), aspect, 0.1, 2000.0) * self.view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
