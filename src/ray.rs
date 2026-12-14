//! A ray with an origin and a direction.

use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct Ray {
    pub origin: Vec3,
    /// Unit length for world-space rays built with `Ray::new`. Rays moved into
    /// a shape's local space keep an unnormalized direction (see `Transform`).
    pub direction: Vec3,
}

impl Ray {
    /// Creates a ray; the direction is normalized so `t` measures distance.
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self {
            origin,
            direction: direction.normalize(),
        }
    }

    /// Point along the ray at parameter `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.direction * t
    }
}
