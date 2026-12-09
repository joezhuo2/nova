use glam::camera::rh;
use glam::{Mat4, Vec2, Vec3};

const ORBIT: f32 = 0.0035;
const HOME: f32 = 34.0;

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
