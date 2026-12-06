pub mod camera;
pub mod fake;
pub mod live;
pub mod render;
pub mod strand;

use camera::Camera;
use glam::Vec3;
use strand::Strand;

const STARS: usize = 3000;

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
    pub time: f32,
    pub breath: f32,
    pub flare: f32,
    pub usage: f32,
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
        Scene { camera: Camera::new(), strands, stars, time: 0.0, breath: 0.0, flare: 0.0, usage: 0.0, rng }
    }

    pub fn update(&mut self, dt: f32, cursor_ray: Option<(Vec3, Vec3)>) {
        self.time += dt;
        self.camera.update(dt);
        let working = self.strands.iter().filter(|s| s.working).count().min(12) as f32;
        self.breath += dt * (0.6 + 0.15 * working);
        self.flare *= (-3.0 * dt).exp();
        fake::tick(&mut self.strands, dt, &mut self.rng);
        for s in &mut self.strands {
            s.step(dt, self.time, cursor_ray);
        }
    }

    pub fn animating(&self) -> bool {
        self.flare > 0.01 || !self.camera.settled() || self.strands.iter().any(Strand::animating)
    }
}
