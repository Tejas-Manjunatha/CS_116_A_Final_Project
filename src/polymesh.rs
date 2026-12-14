//! PolyMesh shape: an indexed triangle mesh.
//!
//! Vertices and normals are stored once each in their own arrays, and every
//! triangle holds indices into both. The two sets of indices are separate, so
//! triangles can share a vertex position while using different normals there
//! (a hard edge) or share the normal as well (a smooth edge).

use crate::bvh::{Aabb, Bvh};
use crate::film::Color;
use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{LocalHit, Shape};
use crate::transform::Transform;
use glam::Vec3;

/// How far outside a triangle (as a fraction of its size) still counts as a hit.
///
/// A ray through an edge shared by two triangles should hit at least one, but
/// rounding can put it just outside both. It then slips through the crack and
/// leaves a speck of background. Growing every triangle by a hair closes the
/// cracks, and is far too small to see.
const EDGE_TOLERANCE: f32 = 1e-4;

/// Indices of one triangle's corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Triangle {
    /// Indices into `PolyMesh::vertices`.
    pub vertices: [usize; 3],
    /// Indices into `PolyMesh::normals`, or `None` to shade the triangle flat.
    pub normals: Option<[usize; 3]>,
}

impl Triangle {
    /// Ray/triangle intersection, from Moller and Trumbore, "Fast, minimum
    /// storage ray-triangle intersection" (1997).
    ///
    /// A point in the triangle is p = a + beta*(b - a) + gamma*(c - a), so
    /// setting it equal to the ray o + t*d gives three equations in t, beta and
    /// gamma, solved here with Cramer's rule. The hit is inside the triangle
    /// when beta >= 0, gamma >= 0 and beta + gamma <= 1, give or take
    /// `tolerance`.
    ///
    /// `corners` and `normals` are this triangle's data fetched from the mesh.
    fn hit(
        corners: [Vec3; 3],
        normals: Option<[Vec3; 3]>,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        tolerance: f32,
    ) -> Option<LocalHit> {
        let [a, b, c] = corners;
        let edge1 = b - a;
        let edge2 = c - a;

        let p = ray.direction.cross(edge2);
        let det = edge1.dot(p);
        // Zero when the ray is parallel to the triangle (or it has no area).
        if det.abs() < 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;

        let to_origin = ray.origin - a;
        let beta = to_origin.dot(p) * inv_det;
        if !(-tolerance..=1.0 + tolerance).contains(&beta) {
            return None;
        }
        let q = to_origin.cross(edge1);
        let gamma = ray.direction.dot(q) * inv_det;
        if gamma < -tolerance || beta + gamma > 1.0 + tolerance {
            return None;
        }
        let t = edge2.dot(q) * inv_det;
        if t <= t_min || t >= t_max {
            return None;
        }

        let face_normal = edge1.cross(edge2);
        let Some([na, nb, nc]) = normals else {
            return Some(LocalHit::new(t, face_normal));
        };
        // Weighted average of the vertex normals. The weights are the
        // barycentric coordinates (alpha, beta, gamma) of the hit point.
        let alpha = 1.0 - beta - gamma;
        let normal = na * alpha + nb * beta + nc * gamma;
        if normal.length_squared() < 1e-12 {
            return Some(LocalHit::new(t, face_normal)); // normals cancelled out
        }
        // The vertex normals say which side is the outside, whichever way
        // round the corners are listed.
        let face_normal = if face_normal.dot(normal) < 0.0 {
            -face_normal
        } else {
            face_normal
        };
        Some(LocalHit {
            face_normal,
            ..LocalHit::new(t, normal)
        })
    }
}

#[derive(Debug, Clone)]
pub struct PolyMesh {
    /// What the mesh is, for messages and tests.
    #[allow(dead_code)]
    pub name: String,
    pub vertices: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub triangles: Vec<Triangle>,
    pub transform: Transform,
    pub material: Material,
    /// Tree used to find hits quickly. Without one, every triangle is tested.
    bvh: Option<Bvh>,
    /// `EDGE_TOLERANCE`, or 0 to bring back the crack bug.
    edge_tolerance: f32,
}

/// How many tests were done to find a ray's closest hit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TestCounts {
    pub boxes: u32,
    pub triangles: u32,
}

impl TestCounts {
    pub fn total(&self) -> u32 {
        self.boxes + self.triangles
    }
}

impl PolyMesh {
    /// Mesh with no transform and a plain gray material.
    /// Panics if a triangle refers to a vertex or normal that does not exist.
    pub fn new(
        name: &str,
        vertices: Vec<Vec3>,
        normals: Vec<Vec3>,
        triangles: Vec<Triangle>,
    ) -> Self {
        for tri in &triangles {
            assert!(
                tri.vertices.iter().all(|&i| i < vertices.len())
                    && tri.normals.iter().flatten().all(|&i| i < normals.len()),
                "mesh '{name}' has an index out of range: {tri:?}"
            );
        }
        Self {
            name: name.to_string(),
            vertices,
            normals,
            triangles,
            transform: Transform::default(),
            material: Material::lambert(Color::splat(0.5)),
            bvh: None,
            edge_tolerance: EDGE_TOLERANCE,
        }
    }

    pub fn with_transform(mut self, transform: Transform) -> Self {
        self.transform = transform;
        self
    }

    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Turns off the fix for cracks between triangles, to show what it does.
    pub fn with_cracks(mut self) -> Self {
        self.edge_tolerance = 0.0;
        self
    }

    /// Replaces the normals with one smooth normal per vertex: the average of
    /// the faces around it, weighted by area. For models saved without normals.
    pub fn with_smooth_normals(mut self) -> Self {
        let mut sums = vec![Vec3::ZERO; self.vertices.len()];
        for tri in &mut self.triangles {
            let [a, b, c] = tri.vertices.map(|i| self.vertices[i]);
            // The cross product's length is twice the triangle's area.
            let weighted = (b - a).cross(c - a);
            for i in tri.vertices {
                sums[i] += weighted;
            }
            tri.normals = Some(tri.vertices);
        }
        self.normals = sums.into_iter().map(Vec3::normalize_or_zero).collect();
        self
    }

    /// Builds a BVH with at most `max_leaf` triangles per leaf, and puts the
    /// triangles in the order its leaves need.
    pub fn with_bvh(mut self, max_leaf: usize) -> Self {
        let boxes: Vec<Aabb> = self
            .iter_triangles()
            .map(|(corners, _)| triangle_box(corners))
            .collect();
        let (bvh, order) = Bvh::build(&boxes, max_leaf);
        self.triangles = order.iter().map(|&i| self.triangles[i as usize]).collect();
        self.bvh = Some(bvh);
        self
    }

    pub fn bvh(&self) -> Option<&Bvh> {
        self.bvh.as_ref()
    }

    /// Iterates over the triangles, fetching each one's corner positions and
    /// (if it has them) vertex normals.
    pub fn iter_triangles(&self) -> impl Iterator<Item = ([Vec3; 3], Option<[Vec3; 3]>)> + '_ {
        self.fetch(&self.triangles)
    }

    fn fetch<'a>(
        &'a self,
        triangles: &'a [Triangle],
    ) -> impl Iterator<Item = ([Vec3; 3], Option<[Vec3; 3]>)> + 'a {
        triangles.iter().map(|tri| {
            (
                tri.vertices.map(|i| self.vertices[i]),
                tri.normals.map(|n| n.map(|i| self.normals[i])),
            )
        })
    }

    /// Linear search: hit tests each of the given triangles and keeps the
    /// closest hit. Used on the whole mesh without a BVH, and on one leaf at a
    /// time with one.
    fn closest_hit(
        &self,
        triangles: &[Triangle],
        ray: &Ray,
        t_min: f32,
        t_max: f32,
    ) -> Option<LocalHit> {
        let mut closest = None;
        let mut closest_t = t_max;
        for (corners, normals) in self.fetch(triangles) {
            if let Some(hit) =
                Triangle::hit(corners, normals, ray, t_min, closest_t, self.edge_tolerance)
            {
                closest_t = hit.t;
                closest = Some(hit);
            }
        }
        closest
    }

    /// Finds the closest hit for a ray in local space, using the BVH if there
    /// is one. The last two functions are called with each box test and with
    /// the number of triangles in each group tested.
    #[inline]
    fn search(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        on_box_test: impl FnMut(),
        mut on_triangle_tests: impl FnMut(usize),
    ) -> Option<LocalHit> {
        let Some(bvh) = &self.bvh else {
            on_triangle_tests(self.triangles.len());
            return self.closest_hit(&self.triangles, ray, t_min, t_max);
        };
        let mut closest = None;
        bvh.traverse(ray, t_min, t_max, on_box_test, |leaf, closest_t| {
            on_triangle_tests(leaf.len());
            match self.closest_hit(&self.triangles[leaf], ray, t_min, closest_t) {
                Some(hit) => {
                    closest = Some(hit);
                    hit.t
                }
                None => closest_t,
            }
        });
        closest
    }

    /// Finds the distance to the closest hit for a world-space ray, adding the
    /// tests it took to `counts`.
    pub fn count_tests(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        counts: &mut TestCounts,
    ) -> Option<f32> {
        let local_ray = self.transform.ray_to_local(ray);
        let TestCounts { boxes, triangles } = counts;
        let hit = self.search(
            &local_ray,
            t_min,
            t_max,
            || *boxes += 1,
            |n| *triangles += n as u32,
        );
        hit.map(|h| h.t)
    }
}

/// Bounding box of a triangle, with room for the hits that `EDGE_TOLERANCE`
/// allows just outside its edges. Without that room the BVH would skip some of
/// them and bring back the cracks.
fn triangle_box(corners: [Vec3; 3]) -> Aabb {
    let exact = Aabb::around(&corners);
    let size = (exact.max - exact.min).max_element();
    // The second part covers rounding in the coordinates themselves.
    let largest = exact.min.abs().max(exact.max.abs()).max_element();
    exact.padded(2.0 * EDGE_TOLERANCE * size + 8.0 * f32::EPSILON * largest)
}

impl Shape for PolyMesh {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn material(&self) -> &Material {
        &self.material
    }

    fn local_hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<LocalHit> {
        self.search(ray, t_min, t_max, || {}, |_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    const EPS: f32 = 1e-5;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// Right triangle in the z = 0 plane, facing +z.
    fn triangle(normals: Option<[Vec3; 3]>) -> PolyMesh {
        PolyMesh::new(
            "tri",
            vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
            normals.map(|n| n.to_vec()).unwrap_or_default(),
            vec![Triangle {
                vertices: [0, 1, 2],
                normals: normals.map(|_| [0, 1, 2]),
            }],
        )
    }

    fn down_z(x: f32, y: f32) -> Ray {
        Ray::new(v(x, y, 5.0), Vec3::NEG_Z)
    }

    #[test]
    fn hit_inside_triangle() {
        let tri = triangle(None);
        let hit = tri
            .hit(&down_z(0.25, 0.25), 0.0, f32::INFINITY)
            .expect("should hit");
        assert!((hit.t - 5.0).abs() < EPS);
        assert!(hit.point.abs_diff_eq(v(0.25, 0.25, 0.0), EPS));
        assert!(hit.normal.abs_diff_eq(Vec3::Z, EPS));
    }

    #[test]
    fn misses_just_outside_each_edge() {
        let tri = triangle(None);
        for (x, y) in [(0.5, -0.01), (-0.01, 0.5), (0.51, 0.51), (1.5, 0.0)] {
            assert!(
                tri.hit(&down_z(x, y), 0.0, f32::INFINITY).is_none(),
                "({x}, {y}) should miss"
            );
        }
    }

    #[test]
    fn parallel_behind_and_too_far_are_ignored() {
        let tri = triangle(None);
        let parallel = Ray::new(v(-1.0, 0.25, 0.0), Vec3::X);
        assert!(tri.hit(&parallel, 0.0, f32::INFINITY).is_none());
        let away = Ray::new(v(0.25, 0.25, 5.0), Vec3::Z);
        assert!(tri.hit(&away, 0.0, f32::INFINITY).is_none());
        assert!(tri.hit(&down_z(0.25, 0.25), 0.0, 4.0).is_none());
    }

    #[test]
    fn back_side_is_hit_with_normal_facing_ray() {
        let r = Ray::new(v(0.25, 0.25, -5.0), Vec3::Z);
        let tri = triangle(None);
        let hit = tri.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!(hit.normal.abs_diff_eq(Vec3::NEG_Z, EPS));
    }

    #[test]
    fn normal_is_weighted_average_of_vertex_normals() {
        let n = [
            v(0.0, 0.0, 1.0),
            v(0.6, 0.0, 0.8), // at (1, 0)
            v(0.0, 0.6, 0.8), // at (0, 1)
        ];
        let tri = triangle(Some(n));
        // Weights at (0.2, 0.3): alpha = 0.5, beta = 0.2, gamma = 0.3.
        let hit = tri.hit(&down_z(0.2, 0.3), 0.0, f32::INFINITY).unwrap();
        let expected = (n[0] * 0.5 + n[1] * 0.2 + n[2] * 0.3).normalize();
        assert!(hit.normal.abs_diff_eq(expected, EPS));
        // The true surface normal is unaffected.
        assert!(hit.face_normal.abs_diff_eq(Vec3::Z, EPS));
        // Next to a corner, that corner's normal dominates.
        let hit = tri.hit(&down_z(0.9999, 0.00005), 0.0, 10.0).unwrap();
        assert!(hit.normal.abs_diff_eq(n[1], 1e-3));
    }

    #[test]
    fn smooth_normal_is_not_flipped_at_grazing_angles() {
        // The shading normal leans 60 degrees toward +x. A ray coming from -x
        // at a shallow angle hits the front side, but sees that normal from
        // behind. It must be kept, not flipped.
        let n = v(60f32.to_radians().sin(), 0.0, 60f32.to_radians().cos());
        let direction = v(1.0, 0.0, -0.2);
        let r = Ray::new(v(0.25, 0.25, 0.0) - direction, direction);
        let tri = triangle(Some([n; 3]));
        let hit = tri.hit(&r, 0.0, 10.0).unwrap();
        assert!(n.dot(r.direction) > 0.0);
        assert!(hit.normal.abs_diff_eq(n, EPS));
        assert!(hit.face_normal.abs_diff_eq(Vec3::Z, EPS));
    }

    #[test]
    fn vertex_normals_override_winding() {
        // Same triangle listed clockwise, with normals that still say +z.
        let mut tri = triangle(Some([Vec3::Z; 3]));
        tri.triangles[0].vertices = [0, 2, 1];
        let hit = tri.hit(&down_z(0.25, 0.25), 0.0, 10.0).unwrap();
        assert!(hit.normal.abs_diff_eq(Vec3::Z, EPS));
        assert!(hit.face_normal.abs_diff_eq(Vec3::Z, EPS));
    }

    #[test]
    fn nearest_triangle_wins_regardless_of_order() {
        let vertices = vec![
            v(-1.0, -1.0, 0.0),
            v(1.0, -1.0, 0.0),
            v(0.0, 1.0, 0.0),
            v(-1.0, -1.0, 2.0),
            v(1.0, -1.0, 2.0),
            v(0.0, 1.0, 2.0),
        ];
        let flat = |vertices| Triangle {
            vertices,
            normals: None,
        };
        let (far, near) = (flat([0, 1, 2]), flat([3, 4, 5]));
        for order in [vec![far, near], vec![near, far]] {
            let mesh = PolyMesh::new("two", vertices.clone(), vec![], order);
            let hit = mesh.hit(&down_z(0.0, 0.0), 0.0, f32::INFINITY).unwrap();
            assert!((hit.t - 3.0).abs() < EPS);
        }
    }

    #[test]
    fn transform_moves_hit_point_and_normal() {
        // Scale by 2, turn to face +x, then move to x = 3.
        let xf = Transform::new(
            v(3.0, 0.0, 0.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::splat(2.0),
        );
        let mesh = triangle(None).with_transform(xf);
        let r = Ray::new(v(10.0, 0.5, -0.5), Vec3::NEG_X);
        let hit = mesh.hit(&r, 0.0, f32::INFINITY).expect("should hit");
        assert!((hit.t - 7.0).abs() < 1e-4);
        assert!(hit.point.abs_diff_eq(v(3.0, 0.5, -0.5), 1e-4));
        assert!(hit.normal.abs_diff_eq(Vec3::X, EPS));
    }

    #[test]
    fn smooth_normals_average_the_adjacent_faces() {
        // Two equal faces meeting at a right angle along the y axis.
        let mesh = PolyMesh::new(
            "fold",
            vec![Vec3::ZERO, Vec3::Y, Vec3::X, Vec3::Z],
            vec![],
            vec![
                Triangle {
                    vertices: [0, 2, 1], // faces +z
                    normals: None,
                },
                Triangle {
                    vertices: [0, 1, 3], // faces +x
                    normals: None,
                },
            ],
        )
        .with_smooth_normals();
        let shared = v(1.0, 0.0, 1.0).normalize();
        assert!(mesh.normals[0].abs_diff_eq(shared, EPS));
        assert!(mesh.normals[1].abs_diff_eq(shared, EPS));
        assert!(mesh.normals[2].abs_diff_eq(Vec3::Z, EPS));
        assert!(mesh.normals[3].abs_diff_eq(Vec3::X, EPS));
    }

    /// Compares a mesh with and without a BVH on one ray.
    fn assert_same_hit(linear: &PolyMesh, tree: &PolyMesh, ray: &Ray) -> bool {
        let expected = linear.hit(ray, 1e-4, f32::INFINITY);
        let found = tree.hit(ray, 1e-4, f32::INFINITY);
        match (&expected, &found) {
            (None, None) => false,
            // The distance must be exactly the same, not just close.
            (Some(a), Some(b)) if a.t == b.t => {
                assert!(a.normal.abs_diff_eq(b.normal, 1e-3));
                true
            }
            _ => panic!("linear {expected:?}, BVH {found:?} for {ray:?}"),
        }
    }

    #[test]
    fn bvh_handles_flat_and_empty_triangles() {
        // Two flat squares facing +z, plus triangles with no area: one
        // collapsed to a line and one to a point.
        let mut vertices = Vec::new();
        for z in [0.0, -2.0] {
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                vertices.push(v(x, y, z));
            }
        }
        let triangles = [
            [0, 1, 2],
            [0, 2, 3],
            [4, 5, 6],
            [4, 6, 7],
            [0, 0, 2],
            [5, 5, 5],
        ]
        .map(|vertices| Triangle {
            vertices,
            normals: None,
        })
        .to_vec();
        let linear = PolyMesh::new("flat", vertices, vec![], triangles);
        let tree = linear.clone().with_bvh(1);
        let mut hits = 0;
        // Straight down the z axis, including exactly along edges and corners,
        // and in the plane of each square.
        for i in -2..=10 {
            for j in -2..=10 {
                let (a, b) = (i as f32 / 8.0, j as f32 / 8.0);
                hits += assert_same_hit(&linear, &tree, &down_z(a, b)) as usize;
                for z in [0.0, -2.0] {
                    let sideways = Ray::new(v(-3.0, a, z), Vec3::X);
                    assert_same_hit(&linear, &tree, &sideways);
                }
            }
        }
        assert_eq!(hits, 9 * 9);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn bad_index_is_rejected() {
        PolyMesh::new(
            "bad",
            vec![Vec3::ZERO],
            vec![],
            vec![Triangle {
                vertices: [0, 1, 2],
                normals: None,
            }],
        );
    }
}
