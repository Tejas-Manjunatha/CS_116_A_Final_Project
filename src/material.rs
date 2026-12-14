//! Surface materials and the Blinn-Phong shader.

use crate::film::Color;
use crate::ray::Ray;
use crate::scene::Scene;
use crate::shape::HitRecord;
use crate::texture::Texture;
use glam::Vec2;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Material {
    /// Diffuse (Lambert) reflectance, kd. Multiplied by the texture if there
    /// is one, so use white to show the picture's own colors.
    pub diffuse: Color,
    /// Specular reflectance, ks.
    pub specular: Color,
    /// Phong exponent p: higher values give smaller, sharper highlights.
    pub shininess: f32,
    /// Light the surface gives off by itself, whatever the lighting.
    pub emissive: Color,
    /// Picture wrapped around the shape. Shared, so cloning a material does
    /// not copy the image.
    pub texture: Option<Arc<Texture>>,
}

impl Material {
    pub fn blinn_phong(diffuse: Color, specular: Color, shininess: f32) -> Self {
        Self {
            diffuse,
            specular,
            shininess,
            emissive: Color::ZERO,
            texture: None,
        }
    }

    /// Pure Lambert material: Blinn-Phong with no specular term.
    pub fn lambert(diffuse: Color) -> Self {
        Self::blinn_phong(diffuse, Color::ZERO, 1.0)
    }

    /// Glows with a constant color and reflects nothing.
    #[allow(dead_code)] // not used by the desert scene
    pub fn glowing(color: Color) -> Self {
        Self {
            emissive: color,
            ..Self::lambert(Color::ZERO)
        }
    }

    #[allow(dead_code)] // not used by the desert scene
    pub fn with_texture(mut self, texture: Arc<Texture>) -> Self {
        self.texture = Some(texture);
        self
    }

    /// Diffuse color at texture coordinates `uv`.
    fn diffuse_at(&self, uv: Vec2) -> Color {
        match &self.texture {
            Some(texture) => self.diffuse * texture.sample(uv),
            None => self.diffuse,
        }
    }
}

/// Blinn-Phong shading at a hit point:
///
///   L = ke + ka*kd + sum over visible lights of I * (kd * max(0, n.l) + ks * max(0, n.h)^p)
///
/// where ke is the light the surface gives off, kd comes from the texture if the
/// material has one, ka is the scene's ambient light
/// for that normal, l points to the light, v points to
/// the viewer and h = normalize(l + v). Lights blocked by another shape (shadows)
/// contribute nothing.
pub fn shade_pixel(scene: &Scene, ray: &Ray, hit: &HitRecord) -> Color {
    let m = hit.material;
    let diffuse = m.diffuse_at(hit.uv);
    let n = hit.normal;
    let v = -ray.direction;

    let mut color = m.emissive + scene.ambient_light(n) * diffuse;
    for light in &scene.lights {
        let l = (light.position - hit.point).normalize();
        let n_dot_l = n.dot(l);
        // Light is behind the surface, or something is in the way.
        if n_dot_l <= 0.0 || scene.in_shadow(hit.point, hit.face_normal, light.position) {
            continue;
        }
        let h = (l + v).normalize();
        let specular = n.dot(h).max(0.0).powf(m.shininess);
        color += light.intensity * (diffuse * n_dot_l + m.specular * specular);
    }
    color
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::PointLight;
    use crate::plane::Plane;
    use crate::scene::Sky;
    use crate::sphere::Sphere;
    use glam::Vec3;

    const EPS: f32 = 1e-5;

    fn scene_with_light(light_pos: Vec3) -> Scene {
        Scene {
            shapes: vec![],
            lights: vec![PointLight::new(light_pos, Color::ONE)],
            ambient_above: Color::splat(0.1),
            ambient_below: Color::splat(0.1),
            sky: Sky::solid(Color::ZERO),
        }
    }

    /// Hit at the origin on a +y facing surface, seen by a ray coming straight down.
    fn hit_with(material: &Material) -> (Ray, HitRecord<'_>) {
        let ray = Ray::new(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        let hit = HitRecord {
            t: 5.0,
            point: Vec3::ZERO,
            normal: Vec3::Y,
            face_normal: Vec3::Y,
            uv: Vec2::ZERO,
            material,
        };
        (ray, hit)
    }

    #[test]
    fn lambert_light_overhead() {
        let kd = Color::new(0.8, 0.4, 0.2);
        let scene = scene_with_light(Vec3::new(0.0, 10.0, 0.0));
        let material = Material::lambert(kd);
        let (ray, hit) = hit_with(&material);
        // ambient + kd * (n.l = 1)
        let expected = kd * 0.1 + kd;
        assert!(shade_pixel(&scene, &ray, &hit).abs_diff_eq(expected, EPS));
    }

    #[test]
    fn lambert_follows_cosine_law() {
        let kd = Color::ONE;
        // Light at 60 degrees from the normal: n.l = cos 60 = 0.5.
        let angle = 60f32.to_radians();
        let scene = scene_with_light(Vec3::new(angle.sin(), angle.cos(), 0.0) * 10.0);
        let material = Material::lambert(kd);
        let (ray, hit) = hit_with(&material);
        let expected = Color::splat(0.1 + 0.5);
        assert!(shade_pixel(&scene, &ray, &hit).abs_diff_eq(expected, EPS));
    }

    #[test]
    fn blinn_phong_peak_highlight() {
        // Light and viewer both straight above, so h = n and n.h = 1.
        let kd = Color::new(0.5, 0.0, 0.0);
        let ks = Color::splat(0.4);
        let scene = scene_with_light(Vec3::new(0.0, 10.0, 0.0));
        let material = Material::blinn_phong(kd, ks, 50.0);
        let (ray, hit) = hit_with(&material);
        let expected = kd * 0.1 + kd + ks;
        assert!(shade_pixel(&scene, &ray, &hit).abs_diff_eq(expected, EPS));
    }

    #[test]
    fn higher_shininess_gives_tighter_highlight() {
        // Light off to the side, so n.h < 1 and the highlight falls off with p.
        let scene = scene_with_light(Vec3::new(3.0, 10.0, 0.0));
        let shade = |p| {
            let material = Material::blinn_phong(Color::ZERO, Color::ONE, p);
            let (ray, hit) = hit_with(&material);
            shade_pixel(&scene, &ray, &hit).x
        };
        assert!(shade(10.0) > shade(100.0));
        assert!(shade(100.0) > shade(1000.0));
    }

    #[test]
    fn light_behind_surface_gives_ambient_only() {
        let kd = Color::ONE;
        let scene = scene_with_light(Vec3::new(0.0, -10.0, 0.0));
        let material = Material::blinn_phong(kd, Color::ONE, 10.0);
        let (ray, hit) = hit_with(&material);
        assert!(shade_pixel(&scene, &ray, &hit).abs_diff_eq(Color::splat(0.1), EPS));
    }

    #[test]
    fn shadowed_point_gives_ambient_only() {
        let kd = Color::ONE;
        let mut scene = scene_with_light(Vec3::new(0.0, 10.0, 0.0));
        scene.shapes.push(Box::new(Sphere::new(
            Vec3::new(0.0, 5.0, 0.0),
            1.0,
            Material::lambert(kd),
        )));
        scene.shapes.push(Box::new(Plane::new(
            Vec3::ZERO,
            Vec3::Y,
            Material::lambert(kd),
        )));
        let material = Material::lambert(kd);
        let (ray, hit) = hit_with(&material);
        assert!(shade_pixel(&scene, &ray, &hit).abs_diff_eq(Color::splat(0.1), EPS));
    }

    #[test]
    fn glowing_material_ignores_lighting() {
        let glow = Color::new(0.9, 0.8, 0.7);
        let material = Material::glowing(glow);
        for light in [Vec3::new(0.0, 10.0, 0.0), Vec3::new(0.0, -10.0, 0.0)] {
            let (ray, hit) = hit_with(&material);
            assert_eq!(shade_pixel(&scene_with_light(light), &ray, &hit), glow);
        }
    }
}
