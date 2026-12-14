//! Pinhole camera: builds an orthonormal basis from eye/target/up and
//! generates rays through normalized viewplane coordinates (s, t).

use crate::ray::Ray;
use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    // Camera basis: u = right, v = up, w = backward (camera looks along -w).
    pub u: Vec3,
    pub v: Vec3,
    #[allow(dead_code)] // part of the basis; only u and v are needed by get_ray
    pub w: Vec3,
    // Viewplane size at distance 1 in front of the eye.
    pub viewport_w: f32,
    pub viewport_h: f32,
    lower_left: Vec3,
}

impl Camera {
    /// * `eye`      - camera position
    /// * `target`   - point the camera looks at
    /// * `up`       - world up hint (need not be perpendicular to the view direction)
    /// * `vfov_deg` - vertical field of view in degrees
    /// * `aspect`   - width / height of the image
    pub fn new(eye: Vec3, target: Vec3, up: Vec3, vfov_deg: f32, aspect: f32) -> Self {
        // Basis (slides 10, 12): w points from the target back to the eye,
        // u = up x w is right, v = w x u is the camera's true up.
        let w = (eye - target).normalize();
        let u = up.cross(w).normalize();
        let v = w.cross(u);

        // Viewplane (slide 7) at distance 1.
        let viewport_h = 2.0 * (vfov_deg.to_radians() / 2.0).tan();
        let viewport_w = aspect * viewport_h;
        let lower_left = eye - w - u * (viewport_w / 2.0) - v * (viewport_h / 2.0);

        Self {
            eye,
            u,
            v,
            w,
            viewport_w,
            viewport_h,
            lower_left,
        }
    }

    /// Returns the ray from the eye through normalized viewplane coordinate
    /// (s, t) in [0, 1], where (0, 0) is the lower-left corner and (1, 1) the upper-right.
    pub fn get_ray(&self, s: f32, t: f32) -> Ray {
        let point_on_plane =
            self.lower_left + self.u * (s * self.viewport_w) + self.v * (t * self.viewport_h);
        Ray::new(self.eye, point_on_plane - self.eye)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    /// Camera at the origin looking down -z, 90° vertical FOV, aspect 1.
    /// The viewplane at z = -1 then spans x and y in [-1, 1].
    fn test_camera() -> Camera {
        Camera::new(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, 1.0)
    }

    fn assert_orthonormal(cam: &Camera) {
        for b in [cam.u, cam.v, cam.w] {
            assert!((b.length() - 1.0).abs() < EPS, "{b} not unit length");
        }
        assert!(cam.u.dot(cam.v).abs() < EPS);
        assert!(cam.u.dot(cam.w).abs() < EPS);
        assert!(cam.v.dot(cam.w).abs() < EPS);
    }

    #[test]
    fn basis_is_orthonormal_and_correct() {
        let cam = test_camera();
        assert_orthonormal(&cam);
        assert!(cam.u.abs_diff_eq(Vec3::X, EPS));
        assert!(cam.v.abs_diff_eq(Vec3::Y, EPS));
        assert!(cam.w.abs_diff_eq(Vec3::Z, EPS));
    }

    /// Worked example from the lecture slides, values computed by hand.
    #[test]
    fn slide_example_basis() {
        let cam = Camera::new(
            Vec3::new(-0.5, 3.0, 4.4),
            Vec3::new(0.0, 0.6, 0.0),
            Vec3::Y,
            90.0,
            1.0,
        );
        assert_orthonormal(&cam);
        let tol = 1e-3;
        assert!(
            cam.w.abs_diff_eq(Vec3::new(-0.099, 0.476, 0.874), tol),
            "w = {}",
            cam.w
        );
        assert!(
            cam.u.abs_diff_eq(Vec3::new(0.994, 0.0, 0.113), tol),
            "u = {}",
            cam.u
        );
        assert!(
            cam.v.abs_diff_eq(Vec3::new(0.054, 0.879, -0.473), tol),
            "v = {}",
            cam.v
        );
    }

    #[test]
    fn center_ray_points_at_target() {
        let cam = test_camera();
        let r = cam.get_ray(0.5, 0.5);
        assert!(r.origin.abs_diff_eq(Vec3::ZERO, EPS));
        assert!(r.direction.abs_diff_eq(Vec3::NEG_Z, EPS));
    }

    #[test]
    fn corner_rays_hit_expected_viewplane_corners() {
        let cam = test_camera();
        let cases = [
            ((0.0, 0.0), Vec3::new(-1.0, -1.0, -1.0)), // lower-left
            ((1.0, 0.0), Vec3::new(1.0, -1.0, -1.0)),  // lower-right
            ((0.0, 1.0), Vec3::new(-1.0, 1.0, -1.0)),  // upper-left
            ((1.0, 1.0), Vec3::new(1.0, 1.0, -1.0)),   // upper-right
        ];
        for ((s, t), corner) in cases {
            let r = cam.get_ray(s, t);
            let expected = corner.normalize();
            assert!(
                r.direction.abs_diff_eq(expected, EPS),
                "ray ({s}, {t}) = {}, expected {}",
                r.direction,
                expected
            );
        }
    }

    #[test]
    fn arbitrary_camera_center_ray_points_at_target() {
        let eye = Vec3::new(3.0, 4.0, 5.0);
        let target = Vec3::new(-1.0, 0.5, -2.0);
        let cam = Camera::new(eye, target, Vec3::Y, 60.0, 4.0 / 3.0);
        let r = cam.get_ray(0.5, 0.5);
        assert!(r.origin.abs_diff_eq(eye, EPS));
        assert!(r.direction.abs_diff_eq((target - eye).normalize(), EPS));
    }
}
