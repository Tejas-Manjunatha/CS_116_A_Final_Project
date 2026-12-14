//! Sphere shape: a unit sphere at the origin in local space, placed and
//! sized in the world by its transform.

use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{LocalHit, Shape};
use crate::transform::Transform;
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone)]
pub struct Sphere {
    pub transform: Transform,
    pub material: Material,
}

impl Sphere {
    pub fn new(center: Vec3, radius: f32, material: Material) -> Self {
        Self {
            transform: Transform::new(center, Quat::IDENTITY, Vec3::splat(radius)),
            material,
        }
    }

    /// Turns the sphere (and the texture on it) about its center.
    pub fn with_rotation(mut self, rotation: Quat) -> Self {
        let xf = &self.transform;
        self.transform = Transform::new(xf.translation(), rotation, xf.scale());
        self
    }
}

/// Maps a point on the unit sphere to texture coordinates (u, v).
///
/// The point is first written in spherical coordinates:
///   alpha = angle around the y axis, -pi to pi. Zero is at +z and it grows
///           toward +x. On a globe this is longitude, positive to the east.
///   theta = angle down from the north pole (+y), 0 to pi.
/// Both are then scaled to run from 0 to 1:
///   u: 0 is the picture's left edge, 0.5 (longitude 0) its middle, 1 its right edge.
///   v: 0 is the north pole and 1 the south pole. Image files store the top
///      row first, so v needs no flip.
/// Seen from outside with +y up, +x is to the right of +z, so east is to the
/// right and the picture is not mirrored.
fn sphere_uv(p: Vec3) -> Vec2 {
    let alpha = p.x.atan2(p.z);
    let theta = p.y.clamp(-1.0, 1.0).acos(); // rounding can push y just past 1
    Vec2::new(alpha / TAU + 0.5, theta / PI)
}

impl Shape for Sphere {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn material(&self) -> &Material {
        &self.material
    }

    /// Substituting the ray p(t) = o + t*d into |p|^2 = 1 gives
    /// a*t^2 + 2*half_b*t + c = 0 with a = d.d, half_b = o.d, c = o.o - 1.
    fn local_hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<LocalHit> {
        let oc = ray.origin;
        let a = ray.direction.dot(ray.direction);
        let half_b = oc.dot(ray.direction);
        let c = oc.dot(oc) - 1.0;

        let disc = half_b * half_b - a * c;
        if disc < 0.0 {
            return None;
        }
        let sqrt_d = disc.sqrt();

        // Try the nearer root first, then the farther one (ray starting inside).
        let mut t = (-half_b - sqrt_d) / a;
        if t <= t_min || t >= t_max {
            t = (-half_b + sqrt_d) / a;
            if t <= t_min || t >= t_max {
                return None;
            }
        }

        // On a unit sphere at the origin, the normal is the hit point itself.
        let p = ray.at(t);
        Some(LocalHit::new(t, p).with_uv(sphere_uv(p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::Color;

    const EPS: f32 = 1e-5;

    fn unit_sphere() -> Sphere {
        Sphere::new(
            Vec3::ZERO,
            1.0,
            Material::lambert(Color::new(1.0, 0.0, 0.0)),
        )
    }

    #[test]
    fn head_on_hit() {
        let r = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::Z);
        let sphere = unit_sphere();
        let hit = sphere.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 4.0).abs() < EPS);
        assert!(hit.point.abs_diff_eq(Vec3::new(0.0, 0.0, -1.0), EPS));
        assert!(hit.normal.abs_diff_eq(Vec3::NEG_Z, EPS));
    }

    #[test]
    fn miss() {
        let r = Ray::new(Vec3::new(2.0, 0.0, -5.0), Vec3::Z);
        assert!(unit_sphere().hit(&r, 0.0, f32::INFINITY).is_none());
    }

    #[test]
    fn tangent_hit() {
        let r = Ray::new(Vec3::new(1.0, 0.0, -5.0), Vec3::Z);
        let sphere = unit_sphere();
        let hit = sphere.hit(&r, 0.0, f32::INFINITY).expect("should graze");
        assert!(hit.point.abs_diff_eq(Vec3::new(1.0, 0.0, 0.0), 1e-3));
    }

    #[test]
    fn sphere_behind_ray_is_ignored() {
        let r = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::Z);
        assert!(unit_sphere().hit(&r, 0.0, f32::INFINITY).is_none());
    }

    #[test]
    fn ray_from_inside_hits_far_side_with_normal_facing_ray() {
        let r = Ray::new(Vec3::ZERO, Vec3::X);
        let sphere = unit_sphere();
        let hit = sphere.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 1.0).abs() < EPS);
        assert!(hit.point.abs_diff_eq(Vec3::X, EPS));
        assert!(hit.normal.abs_diff_eq(Vec3::NEG_X, EPS));
    }

    #[test]
    fn t_max_limits_hits() {
        let r = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::Z);
        assert!(unit_sphere().hit(&r, 0.0, 3.0).is_none());
    }

    #[test]
    fn translated_and_scaled_sphere() {
        let center = Vec3::new(1.0, 2.0, -10.0);
        let s = Sphere::new(center, 3.0, unit_sphere().material.clone());
        let r = Ray::new(Vec3::new(1.0, 2.0, 0.0), Vec3::NEG_Z);
        let hit = s.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        // Near surface is at z = -10 + 3 = -7, i.e. 7 units away.
        assert!((hit.t - 7.0).abs() < 1e-4);
        assert!(hit.point.abs_diff_eq(Vec3::new(1.0, 2.0, -7.0), 1e-4));
        assert!(hit.normal.abs_diff_eq(Vec3::Z, EPS));

        // Off-axis hit: the point lies on the surface and the normal points
        // from the center to the hit point.
        let r = Ray::new(Vec3::new(2.5, 2.0, 0.0), Vec3::NEG_Z);
        let hit = s.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!(((hit.point - center).length() - 3.0).abs() < 1e-4);
        assert!(hit.normal.abs_diff_eq((hit.point - center) / 3.0, 1e-4));
    }

    /// Point on the unit sphere at a longitude (east positive) and latitude
    /// (north positive) in degrees.
    fn lon_lat(lon: f32, lat: f32) -> Vec3 {
        let (lon, lat) = (lon.to_radians(), lat.to_radians());
        Vec3::new(lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos())
    }

    #[test]
    fn uv_at_known_points() {
        for (p, expected) in [
            (Vec3::Z, Vec2::new(0.5, 0.5)),      // longitude 0, equator
            (Vec3::X, Vec2::new(0.75, 0.5)),     // 90 east
            (Vec3::NEG_X, Vec2::new(0.25, 0.5)), // 90 west
        ] {
            assert!(sphere_uv(p).abs_diff_eq(expected, EPS), "{p}");
        }
        assert!(sphere_uv(Vec3::Y).y.abs() < EPS);
        assert!((sphere_uv(Vec3::NEG_Y).y - 1.0).abs() < EPS);
    }

    #[test]
    fn uv_is_evenly_spaced_in_longitude_and_latitude() {
        // What "not stretched" means for this map: equal angles, equal distances.
        for lon in (-170..=170).step_by(20) {
            for lat in (-80..=80).step_by(20) {
                let (lon, lat) = (lon as f32, lat as f32);
                let expected = Vec2::new(0.5 + lon / 360.0, 0.5 - lat / 180.0);
                assert!(sphere_uv(lon_lat(lon, lat)).abs_diff_eq(expected, 1e-4));
            }
        }
    }

    #[test]
    fn rotation_turns_the_texture_with_the_sphere() {
        // Turning by -90 about y brings longitude 90 east (+x) around to +z.
        let s = unit_sphere().with_rotation(Quat::from_rotation_y(-PI / 2.0));
        let r = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z);
        let hit = s.hit(&r, 0.0, f32::INFINITY).unwrap();
        assert!(hit.uv.abs_diff_eq(Vec2::new(0.75, 0.5), EPS));
        assert!(hit.normal.abs_diff_eq(Vec3::Z, EPS));
    }
}
