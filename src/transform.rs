//! Translate / rotate / scale transform for shapes.
//!
//! Each shape is defined in its own local (object) space, e.g. a unit sphere
//! at the origin. The transform places it in the world. To hit test, the ray
//! is moved into local space, and the resulting normal is moved back out.

use crate::ray::Ray;
use glam::{Mat3, Mat4, Quat, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct Transform {
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
    // Cached matrices derived from translation/rotation/scale, so they are
    // not rebuilt or inverted for every ray.
    local_to_world: Mat4,
    world_to_local: Mat4,
    normal_to_world: Mat3,
}

impl Transform {
    /// Builds a transform that scales, then rotates, then translates.
    pub fn new(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        let local_to_world = Mat4::from_scale_rotation_translation(scale, rotation, translation);
        let world_to_local = local_to_world.inverse();
        // Normals transform by the inverse transpose so they stay
        // perpendicular to the surface under non-uniform scale.
        let normal_to_world = Mat3::from_mat4(world_to_local).transpose();
        Self {
            translation,
            rotation,
            scale,
            local_to_world,
            world_to_local,
            normal_to_world,
        }
    }

    #[allow(dead_code)] // accessors for the stored components; used by tests
    pub fn translation(&self) -> Vec3 {
        self.translation
    }

    #[allow(dead_code)]
    pub fn rotation(&self) -> Quat {
        self.rotation
    }

    #[allow(dead_code)]
    pub fn scale(&self) -> Vec3 {
        self.scale
    }

    #[allow(dead_code)]
    pub fn local_to_world(&self) -> Mat4 {
        self.local_to_world
    }

    /// Moves a world-space ray into local space. The direction is deliberately
    /// NOT renormalized, so a hit at parameter `t` in local space is the same
    /// point as `t` along the original world ray.
    pub fn ray_to_local(&self, ray: &Ray) -> Ray {
        Ray {
            origin: self.world_to_local.transform_point3(ray.origin),
            direction: self.world_to_local.transform_vector3(ray.direction),
        }
    }

    /// Moves a local-space surface normal into world space (unit length).
    pub fn normal_to_world(&self, normal: Vec3) -> Vec3 {
        (self.normal_to_world * normal).normalize()
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    #[test]
    fn stores_components() {
        let rot = Quat::from_rotation_y(0.5);
        let xf = Transform::new(Vec3::new(1.0, 2.0, 3.0), rot, Vec3::new(2.0, 2.0, 2.0));
        assert_eq!(xf.translation(), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(xf.rotation(), rot);
        assert_eq!(xf.scale(), Vec3::splat(2.0));
    }

    #[test]
    fn default_is_identity() {
        let xf = Transform::default();
        assert!(xf.local_to_world().abs_diff_eq(Mat4::IDENTITY, EPS));
    }

    #[test]
    fn ray_to_local_undoes_transform() {
        let xf = Transform::new(
            Vec3::new(1.0, 2.0, 3.0),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            Vec3::new(2.0, 1.0, 1.0),
        );
        let ray = Ray::new(Vec3::new(4.0, -1.0, 0.5), Vec3::new(0.3, 0.4, -1.0));
        let local = xf.ray_to_local(&ray);
        // A point at parameter t maps back to the same world point.
        for t in [0.0, 1.0, 2.5] {
            let back = xf.local_to_world().transform_point3(local.at(t));
            assert!(back.abs_diff_eq(ray.at(t), 1e-4), "t = {t}");
        }
    }

    #[test]
    fn normal_stays_perpendicular_under_nonuniform_scale() {
        // Squash a unit sphere into an ellipsoid: (x/2)^2 + y^2 + z^2 = 1.
        let xf = Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::new(2.0, 1.0, 1.0));
        let local_n = Vec3::new(1.0, 1.0, 0.0).normalize();
        let n = xf.normal_to_world(local_n);
        // Tangent of the ellipsoid at the world point (sqrt2, 1/sqrt2, 0).
        let tangent = Vec3::new(2.0, -1.0, 0.0);
        assert!((n.length() - 1.0).abs() < EPS);
        assert!(n.dot(tangent).abs() < EPS);
    }
}
