//! Infinite plane: the y = 0 plane (normal +y) in local space, positioned
//! and tilted in the world by its transform.

use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{LocalHit, Shape};
use crate::transform::Transform;
use glam::{Quat, Vec3};

#[derive(Debug, Clone)]
pub struct Plane {
    pub transform: Transform,
    pub material: Material,
}

impl Plane {
    /// Plane through `point` with the given `normal`.
    pub fn new(point: Vec3, normal: Vec3, material: Material) -> Self {
        let rotation = Quat::from_rotation_arc(Vec3::Y, normal.normalize());
        Self {
            transform: Transform::new(point, rotation, Vec3::ONE),
            material,
        }
    }
}

impl Shape for Plane {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn material(&self) -> &Material {
        &self.material
    }

    /// Solves o.y + t*d.y = 0.
    fn local_hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<LocalHit> {
        // A ray parallel to the plane never hits it.
        if ray.direction.y.abs() < 1e-8 {
            return None;
        }
        let t = -ray.origin.y / ray.direction.y;
        if t <= t_min || t >= t_max {
            return None;
        }
        Some(LocalHit::new(t, Vec3::Y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::Color;

    const EPS: f32 = 1e-5;

    fn ground() -> Plane {
        Plane::new(Vec3::ZERO, Vec3::Y, Material::lambert(Color::splat(0.5)))
    }

    #[test]
    fn hit_from_above() {
        let r = Ray::new(Vec3::new(1.0, 2.0, 3.0), Vec3::NEG_Y);
        let plane = ground();
        let hit = plane.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 2.0).abs() < EPS);
        assert!(hit.point.abs_diff_eq(Vec3::new(1.0, 0.0, 3.0), EPS));
        assert!(hit.normal.abs_diff_eq(Vec3::Y, EPS));
    }

    #[test]
    fn oblique_hit() {
        let r = Ray::new(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0));
        let plane = ground();
        let hit = plane.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 2f32.sqrt()).abs() < EPS);
        assert!(hit.point.abs_diff_eq(Vec3::new(1.0, 0.0, 0.0), EPS));
    }

    #[test]
    fn parallel_ray_misses() {
        let r = Ray::new(Vec3::new(0.0, 1.0, 0.0), Vec3::X);
        assert!(ground().hit(&r, 0.0, f32::INFINITY).is_none());
    }

    #[test]
    fn plane_behind_ray_is_ignored() {
        let r = Ray::new(Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
        assert!(ground().hit(&r, 0.0, f32::INFINITY).is_none());
    }

    #[test]
    fn hit_from_below_flips_normal_toward_ray() {
        let r = Ray::new(Vec3::new(0.0, -1.0, 0.0), Vec3::Y);
        let plane = ground();
        let hit = plane.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!(hit.normal.abs_diff_eq(Vec3::NEG_Y, EPS));
    }

    #[test]
    fn offset_and_tilted_plane() {
        // Wall at x = 5 facing -x.
        let wall = Plane::new(Vec3::new(5.0, 0.0, 0.0), Vec3::NEG_X, ground().material);
        let r = Ray::new(Vec3::new(0.0, 3.0, -2.0), Vec3::X);
        let hit = wall.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 5.0).abs() < 1e-4);
        assert!(hit.point.abs_diff_eq(Vec3::new(5.0, 3.0, -2.0), 1e-4));
        assert!(hit.normal.abs_diff_eq(Vec3::NEG_X, EPS));
    }
}
