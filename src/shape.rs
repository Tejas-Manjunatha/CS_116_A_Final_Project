//! Common interface for everything that can be placed in a scene.

use crate::material::Material;
use crate::ray::Ray;
use crate::transform::Transform;
use glam::{Vec2, Vec3};

/// What the shader needs to know about a ray/shape intersection.
#[derive(Debug, Clone, Copy)]
pub struct HitRecord<'a> {
    /// Distance along the ray.
    pub t: f32,
    /// World-space hit point.
    pub point: Vec3,
    /// World-space unit normal used for shading. On a smooth mesh this is
    /// interpolated from the vertex normals.
    pub normal: Vec3,
    /// World-space unit normal of the actual surface, always facing back
    /// toward the incoming ray. Same as `normal` except on smooth meshes.
    pub face_normal: Vec3,
    /// Texture coordinates of the hit point.
    pub uv: Vec2,
    /// Material of the shape that was hit.
    pub material: &'a Material,
}

/// A hit in a shape's local space. The normals do not have to be unit length.
#[derive(Debug, Clone, Copy)]
pub struct LocalHit {
    pub t: f32,
    /// Normal used for shading.
    pub normal: Vec3,
    /// Normal of the actual surface, on the same side as `normal`.
    pub face_normal: Vec3,
    /// Where the hit point falls in a texture: (0, 0) is the picture's top
    /// left and (1, 1) its bottom right. Only spheres have a mapping so far;
    /// other shapes leave this at zero.
    pub uv: Vec2,
}

impl LocalHit {
    /// Hit on a surface whose shading normal is its true normal.
    pub fn new(t: f32, normal: Vec3) -> Self {
        Self {
            t,
            normal,
            face_normal: normal,
            uv: Vec2::ZERO,
        }
    }

    pub fn with_uv(mut self, uv: Vec2) -> Self {
        self.uv = uv;
        self
    }
}

/// Shapes are only read while rendering, so many threads can share them
/// (`Sync`). `Send` lets a scene be handed to another thread.
pub trait Shape: Send + Sync {
    fn transform(&self) -> &Transform;
    fn material(&self) -> &Material;

    /// Intersects a ray that is already in this shape's local space.
    /// Returns the nearest hit with `t` in (t_min, t_max).
    fn local_hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<LocalHit>;

    /// Intersects a world-space ray with this shape. Shapes only need to
    /// implement `local_hit`; the transform is handled here.
    fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord<'_>> {
        let xf = self.transform();
        let local = self.local_hit(&xf.ray_to_local(ray), t_min, t_max)?;
        let mut normal = xf.normal_to_world(local.normal);
        let mut face_normal = xf.normal_to_world(local.face_normal);
        // The true surface decides which side was hit. An interpolated normal
        // can lean away from the ray near a silhouette even on the front side,
        // so testing it instead would flip the wrong pixels.
        if face_normal.dot(ray.direction) > 0.0 {
            normal = -normal;
            face_normal = -face_normal;
        }
        Some(HitRecord {
            t: local.t,
            point: ray.at(local.t),
            normal,
            face_normal,
            uv: local.uv,
            material: self.material(),
        })
    }
}
