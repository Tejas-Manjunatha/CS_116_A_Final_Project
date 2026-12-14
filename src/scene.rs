//! Scene: the shapes and lights to render, plus closest-hit and shadow queries.

use crate::film::Color;
use crate::light::PointLight;
use crate::material::shade_pixel;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};
use glam::Vec3;

/// Ignore hits closer than this to avoid a ray re-hitting the surface it starts on.
const T_MIN: f32 = 1e-4;
/// Shadow rays start this far off the surface along the normal ("shadow acne" fix).
const SHADOW_BIAS: f32 = 1e-3;

/// What a ray sees when it hits nothing: a color that changes with height above
/// the horizon. Distant surfaces fade into the horizon color, like dusty air.
#[derive(Debug, Clone, Copy)]
pub struct Sky {
    pub horizon: Color,
    pub zenith: Color,
    /// Distance at which about 63% of a surface's color is lost to haze.
    pub haze_distance: f32,
}

impl Sky {
    /// One color in every direction and no haze.
    #[allow(dead_code)] // used by tests
    pub fn solid(color: Color) -> Self {
        Self {
            horizon: color,
            zenith: color,
            haze_distance: f32::INFINITY,
        }
    }

    fn color(&self, direction: Vec3) -> Color {
        // Most of the change happens close to the horizon.
        let height = direction.y.max(0.0);
        self.horizon.lerp(self.zenith, 1.0 - (-5.0 * height).exp())
    }

    fn add_haze(&self, color: Color, distance: f32) -> Color {
        let visible = (-distance / self.haze_distance).exp();
        self.horizon.lerp(color, visible)
    }
}

pub struct Scene {
    pub shapes: Vec<Box<dyn Shape>>,
    pub lights: Vec<PointLight>,
    /// Ambient light, so surfaces facing away from every light are not pure
    /// black. Surfaces facing up get the first color, facing down the second,
    /// and in between a blend, so shaded sides still look rounded.
    pub ambient_above: Color,
    pub ambient_below: Color,
    pub sky: Sky,
}

impl Scene {
    /// Hit tests every shape and returns the closest hit in (t_min, t_max).
    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord<'_>> {
        let mut closest: Option<HitRecord<'_>> = None;
        let mut closest_t = t_max;
        for shape in &self.shapes {
            // Shrinking t_max to the closest hit so far gives correct depth sorting
            // regardless of the order shapes are stored in.
            if let Some(hit) = shape.hit(ray, t_min, closest_t) {
                closest_t = hit.t;
                closest = Some(hit);
            }
        }
        closest
    }

    /// Returns the color seen along `ray`: the shaded closest hit, or the
    /// sky if nothing is hit.
    pub fn trace(&self, ray: &Ray) -> Color {
        match self.hit(ray, T_MIN, f32::INFINITY) {
            Some(hit) => self.sky.add_haze(shade_pixel(self, ray, &hit), hit.t),
            None => self.sky.color(ray.direction),
        }
    }

    /// Ambient light reaching a surface with unit normal `normal`.
    pub fn ambient_light(&self, normal: Vec3) -> Color {
        self.ambient_below
            .lerp(self.ambient_above, 0.5 + 0.5 * normal.y)
    }

    /// True if any shape blocks the straight path from the surface point
    /// (with unit surface `normal`) to `light_pos`.
    pub fn in_shadow(&self, point: Vec3, normal: Vec3, light_pos: Vec3) -> bool {
        let origin = point + normal * SHADOW_BIAS;
        let to_light = light_pos - origin;
        let shadow_ray = Ray::new(origin, to_light);
        // Only blockers between the point and the light count.
        self.hit(&shadow_ray, T_MIN, to_light.length()).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;
    use crate::plane::Plane;
    use crate::sphere::Sphere;

    const RED: Color = Color::new(1.0, 0.0, 0.0);
    const GREEN: Color = Color::new(0.0, 1.0, 0.0);

    /// No lights and full ambient, so a hit shades to exactly its diffuse color.
    fn flat_scene(shapes: Vec<Box<dyn Shape>>) -> Scene {
        Scene {
            shapes,
            lights: vec![],
            ambient_above: Color::ONE,
            ambient_below: Color::ONE,
            sky: Sky::solid(Color::ZERO),
        }
    }

    fn sphere(z: f32, color: Color) -> Box<dyn Shape> {
        Box::new(Sphere::new(
            Vec3::new(0.0, 0.0, z),
            1.0,
            Material::lambert(color),
        ))
    }

    #[test]
    fn nearest_shape_wins_regardless_of_order() {
        let ray = Ray::new(Vec3::ZERO, Vec3::NEG_Z);
        let near_first = flat_scene(vec![sphere(-3.0, RED), sphere(-8.0, GREEN)]);
        let far_first = flat_scene(vec![sphere(-8.0, GREEN), sphere(-3.0, RED)]);
        for scene in [near_first, far_first] {
            assert!((scene.hit(&ray, T_MIN, f32::INFINITY).unwrap().t - 2.0).abs() < 1e-5);
            assert_eq!(scene.trace(&ray), RED);
        }
    }

    #[test]
    fn sphere_in_front_of_plane() {
        let plane = Box::new(Plane::new(
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::Z,
            Material::lambert(GREEN),
        ));
        let scene = flat_scene(vec![plane, sphere(-3.0, RED)]);
        assert_eq!(scene.trace(&Ray::new(Vec3::ZERO, Vec3::NEG_Z)), RED);
        // Off to the side the sphere is missed and the plane behind is hit.
        assert_eq!(
            scene.trace(&Ray::new(Vec3::new(5.0, 0.0, 0.0), Vec3::NEG_Z)),
            GREEN
        );
    }

    #[test]
    fn miss_returns_background() {
        let scene = flat_scene(vec![sphere(-3.0, RED)]);
        assert_eq!(scene.trace(&Ray::new(Vec3::ZERO, Vec3::Y)), Color::ZERO);
    }

    #[test]
    fn shadow_only_when_blocker_is_between_point_and_light() {
        let scene = flat_scene(vec![sphere(5.0, RED)]);
        // Blocker at z = 5 sits between the origin and a light at z = 10...
        assert!(scene.in_shadow(Vec3::ZERO, Vec3::Z, Vec3::new(0.0, 0.0, 10.0)));
        // ...but not between the origin and a light at z = 2.
        assert!(!scene.in_shadow(Vec3::ZERO, Vec3::Z, Vec3::new(0.0, 0.0, 2.0)));
        // Nor when the light is off to the side.
        assert!(!scene.in_shadow(Vec3::ZERO, Vec3::Z, Vec3::new(10.0, 0.0, 0.0)));
    }

    #[test]
    fn surface_does_not_shadow_itself() {
        // Point on top of a sphere with the light straight above it.
        let scene = flat_scene(vec![sphere(0.0, RED)]);
        assert!(!scene.in_shadow(Vec3::Z, Vec3::Z, Vec3::new(0.0, 0.0, 10.0)));
    }
}
