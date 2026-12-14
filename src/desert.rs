//! The benchmark scene: a few round balls on the dry dirt of the American
//! Southwest, with saguaro cactuses around them and mountains behind.
//!
//! Everything is made of triangles, and the same scene can be built at several
//! levels of detail. Between levels only the triangle count changes, so
//! differences in render time come from the count and nothing else.

use crate::camera::Camera;
use crate::film::Color;
use crate::light::PointLight;
use crate::material::Material;
use crate::models::{self, Arm, Fan, Saguaro, SaguaroDetail};
use crate::noise::{cell_border, noise, ridges, smoothstep};
use crate::polymesh::PolyMesh;
use crate::scene::{Scene, Sky};
use crate::shape::Shape;
use crate::transform::Transform;
use glam::{Quat, Vec3};

/// How finely each part of the scene is divided into triangles.
#[derive(Debug, Clone, Copy)]
pub struct Detail {
    pub name: &'static str,
    /// Pieces around each ball, and bands from top to bottom.
    ball: (usize, usize),
    cactus: SaguaroDetail,
    /// Pieces around each mesa, and rings from the ground to the top.
    mesa: (usize, usize),
    /// Grid columns and rows.
    mountains: (usize, usize),
    ground: (usize, usize),
}

/// Exactly 1,000, 100,000 and 1,000,000 triangles (checked by a test).
pub const LEVELS: [Detail; 3] = [
    Detail {
        name: "1k",
        ball: (8, 5),
        cactus: SaguaroDetail {
            segments: 6,
            trunk_rings: 3,
            arm_rings: 4,
        },
        mesa: (8, 4),
        mountains: (16, 2),
        ground: (9, 9),
    },
    Detail {
        name: "100k",
        ball: (80, 41),
        cactus: SaguaroDetail {
            segments: 48,
            trunk_rings: 50,
            arm_rings: 30,
        },
        mesa: (64, 24),
        mountains: (194, 22),
        ground: (100, 111),
    },
    Detail {
        name: "1m",
        ball: (256, 129),
        cactus: SaguaroDetail {
            segments: 144,
            trunk_rings: 160,
            arm_rings: 96,
        },
        mesa: (200, 76),
        mountains: (537, 80),
        ground: (317, 352),
    },
];

struct Ball {
    x: f32,
    z: f32,
    radius: f32,
    color: Color,
    shininess: f32,
}

const BALLS: [Ball; 5] = [
    // Turquoise
    Ball {
        x: -1.15,
        z: -2.2,
        radius: 1.25,
        color: Color::new(0.02, 0.36, 0.38),
        shininess: 90.0,
    },
    // Red
    Ball {
        x: 1.25,
        z: -0.9,
        radius: 0.72,
        color: Color::new(0.58, 0.04, 0.03),
        shininess: 60.0,
    },
    // Ivory
    Ball {
        x: 3.0,
        z: -4.6,
        radius: 0.95,
        color: Color::new(0.74, 0.68, 0.56),
        shininess: 30.0,
    },
    // Cobalt
    Ball {
        x: -2.35,
        z: 0.35,
        radius: 0.42,
        color: Color::new(0.03, 0.07, 0.5),
        shininess: 120.0,
    },
    // Charcoal
    Ball {
        x: 0.1,
        z: 0.75,
        radius: 0.3,
        color: Color::new(0.035, 0.035, 0.04),
        shininess: 200.0,
    },
];

/// Position (x, z) and shape of each cactus.
const CACTUSES: [(f32, f32, Saguaro); 3] = [
    // Tall one on the left
    (
        -4.4,
        -6.0,
        Saguaro {
            height: 4.4,
            radius: 0.3,
            arms: [
                Arm {
                    angle: 10.0,
                    height: 1.7,
                    length: 1.3,
                },
                Arm {
                    angle: 195.0,
                    height: 1.2,
                    length: 1.7,
                },
            ],
        },
    ),
    // Farther back on the right
    (
        7.6,
        -13.0,
        Saguaro {
            height: 5.2,
            radius: 0.34,
            arms: [
                Arm {
                    angle: -20.0,
                    height: 2.5,
                    length: 1.1,
                },
                Arm {
                    angle: 170.0,
                    height: 1.8,
                    length: 1.6,
                },
            ],
        },
    ),
    // Small in the distance, near the middle
    (
        1.8,
        -25.0,
        Saguaro {
            height: 4.8,
            radius: 0.32,
            arms: [
                Arm {
                    angle: 0.0,
                    height: 1.6,
                    length: 1.5,
                },
                Arm {
                    angle: 180.0,
                    height: 2.2,
                    length: 1.2,
                },
            ],
        },
    ),
];

struct Mesa {
    x: f32,
    z: f32,
    radius: f32,
    height: f32,
}

const MESAS: [Mesa; 2] = [
    // Wide one on the left
    Mesa {
        x: -40.0,
        z: -190.0,
        radius: 27.0,
        height: 31.0,
    },
    // Narrow tower (a butte) on the right
    Mesa {
        x: 46.0,
        z: -215.0,
        radius: 11.0,
        height: 30.0,
    },
];

const DIRT: Color = Color::new(0.47, 0.3, 0.18);
const CACTUS_GREEN: Color = Color::new(0.11, 0.2, 0.075);
const RED_ROCK: Color = Color::new(0.48, 0.19, 0.095);
const MOUNTAIN_ROCK: Color = Color::new(0.27, 0.18, 0.16);

const EYE: Vec3 = Vec3::new(0.0, 1.9, 6.5);

const GROUND: Fan = Fan {
    eye: EYE,
    near: 3.0,
    far: 420.0,
    spread: 0.75,
};

const MOUNTAINS: Fan = Fan {
    eye: EYE,
    near: 260.0,
    far: 420.0,
    spread: 0.7,
};

pub fn camera(aspect: f32) -> Camera {
    Camera::new(EYE, Vec3::new(0.15, 1.0, -2.0), Vec3::Y, 40.0, aspect)
}

/// Puts the meshes under the desert sun.
pub fn scene(meshes: Vec<PolyMesh>) -> Scene {
    let shapes = meshes
        .into_iter()
        .map(|mesh| Box::new(mesh) as Box<dyn Shape>)
        .collect();
    Scene {
        shapes,
        // Low sun to the left and slightly behind the camera. It is far enough
        // away that its rays are nearly parallel.
        lights: vec![PointLight::new(
            Vec3::new(-0.75, 0.42, 0.4) * 10_000.0,
            Color::new(1.25, 1.0, 0.72),
        )],
        // Blue light from the sky above and warm light bounced off the dirt.
        ambient_above: Color::new(0.2, 0.25, 0.36),
        ambient_below: Color::new(0.13, 0.085, 0.05),
        sky: Sky {
            horizon: Color::new(0.8, 0.76, 0.66),
            zenith: Color::new(0.06, 0.25, 0.66),
            haze_distance: 900.0,
        },
    }
}

/// Every mesh in the scene.
pub fn meshes(detail: &Detail) -> Vec<PolyMesh> {
    let mut meshes = vec![
        models::land(
            "ground",
            &GROUND,
            detail.ground.0,
            detail.ground.1,
            ground_height,
        )
        .with_material(Material::lambert(DIRT)),
        models::land(
            "mountains",
            &MOUNTAINS,
            detail.mountains.0,
            detail.mountains.1,
            mountain_height,
        )
        .with_material(Material::lambert(MOUNTAIN_ROCK)),
    ];
    for (i, m) in MESAS.iter().enumerate() {
        let seed = 10.0 + 7.0 * i as f32; // gives each one its own outline
        meshes.push(
            models::mesa(m.radius, m.height, seed, detail.mesa.0, detail.mesa.1)
                .with_transform(on_ground(m.x, m.z, 0.0, 1.0))
                .with_material(Material::lambert(RED_ROCK)),
        );
    }
    for (x, z, cactus) in &CACTUSES {
        meshes.push(
            models::saguaro(cactus, &detail.cactus)
                .with_transform(on_ground(*x, *z, 0.0, 1.0))
                .with_material(Material::blinn_phong(
                    CACTUS_GREEN,
                    Color::splat(0.04),
                    15.0,
                )),
        );
    }
    for b in &BALLS {
        meshes.push(
            models::ball(detail.ball.0, detail.ball.1)
                // Sunk in slightly, so it looks like it has weight.
                .with_transform(on_ground(b.x, b.z, 0.96 * b.radius, b.radius))
                .with_material(Material::blinn_phong(
                    b.color,
                    Color::splat(0.45),
                    b.shininess,
                )),
        );
    }
    meshes
}

/// Scales a model and puts its origin at `height` above the ground at (x, z).
fn on_ground(x: f32, z: f32, height: f32, scale: f32) -> Transform {
    Transform::new(
        Vec3::new(x, ground_height(x, z) + height, z),
        Quat::IDENTITY,
        Vec3::splat(scale),
    )
}

/// Height of the dirt: nearly flat, with low rises, small lumps, and patches
/// of dried, cracked mud near the camera.
fn ground_height(x: f32, z: f32) -> f32 {
    let distance = EYE.z - z;
    let rises = 0.3 * noise(x * 0.12, z * 0.12);

    // Fine details fade out where they would be too small to see.
    let nearby = 1.0 - smoothstep(7.0, 20.0, distance);
    let lumps = 0.05 * noise(x * 1.3 + 40.0, z * 1.3) + 0.012 * noise(x * 7.0, z * 7.0 + 30.0);

    let crack = 1.0 - smoothstep(0.0, 0.22, cell_border(x * 1.5, z * 1.5));
    let patches = smoothstep(0.3, 0.55, noise(x * 0.3 + 90.0, z * 0.3));
    let cracks = 0.045 * crack * patches;

    rises + nearby * (lumps - cracks)
}

/// Height of the mountains: jagged ridges that rise from below the ground at
/// the front of the range to a crest in the middle, and drop off behind.
fn mountain_height(x: f32, z: f32) -> f32 {
    let distance = EYE.z - z;
    let middle = MOUNTAINS.row_distance(0.5);
    let envelope = if distance < middle {
        smoothstep(MOUNTAINS.near, middle, distance)
    } else {
        1.0 - smoothstep(middle, MOUNTAINS.far, distance)
    };
    // Broad changes make some parts of the range taller than others.
    let size = 14.0 + 34.0 * noise(x / 95.0 + 4.0, 0.5);
    -2.0 + envelope * size * (0.45 + 0.75 * ridges(x / 60.0, z / 60.0, 5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ray::Ray;

    const ASPECT: f32 = 4.0 / 3.0;

    /// Where a point lands in the image: (0, 0) is the lower left corner and
    /// (1, 1) the upper right.
    fn project(camera: &Camera, point: Vec3) -> (f32, f32) {
        let to_point = point - camera.eye;
        let depth = -to_point.dot(camera.w);
        assert!(depth > 0.0, "{point} is behind the camera");
        (
            0.5 + to_point.dot(camera.u) / depth / camera.viewport_w,
            0.5 + to_point.dot(camera.v) / depth / camera.viewport_h,
        )
    }

    fn assert_in_view(what: &str, point: Vec3) {
        let (s, t) = project(&camera(ASPECT), point);
        assert!(
            (0.01..0.99).contains(&s) && (0.01..0.99).contains(&t),
            "{what} is out of view at ({s:.2}, {t:.2})"
        );
    }

    #[test]
    fn levels_have_exact_triangle_counts() {
        for (detail, expected) in LEVELS.iter().zip([1_000, 100_000, 1_000_000]) {
            let total: usize = meshes(detail).iter().map(|m| m.triangles.len()).sum();
            assert_eq!(total, expected, "{}", detail.name);
        }
    }

    #[test]
    fn no_empty_triangles_or_bad_normals() {
        for mesh in LEVELS[..2].iter().flat_map(meshes) {
            for ([a, b, c], normals) in mesh.iter_triangles() {
                assert!((b - a).cross(c - a).length() > 0.0, "{}", mesh.name);
                for n in normals.unwrap() {
                    assert!((n.length() - 1.0).abs() < 1e-4, "{}", mesh.name);
                }
            }
        }
    }

    #[test]
    fn objects_do_not_overlap() {
        let balls = BALLS.iter().map(|b| (b.x, b.z, b.radius));
        // 3.7 trunk radii is how far the arms reach.
        let cactuses = CACTUSES.iter().map(|(x, z, c)| (*x, *z, 3.7 * c.radius));
        let objects: Vec<_> = balls.chain(cactuses).collect();
        for (i, a) in objects.iter().enumerate() {
            for b in &objects[i + 1..] {
                assert!((a.0 - b.0).hypot(a.1 - b.1) > a.2 + b.2);
            }
        }
    }

    #[test]
    fn everything_fits_in_the_picture() {
        for b in &BALLS {
            let center = on_ground(b.x, b.z, b.radius, 1.0).translation();
            for offset in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
                assert_in_view("ball", center + offset * b.radius);
            }
        }
        for (x, z, cactus) in &CACTUSES {
            let base = on_ground(*x, *z, 0.0, 1.0).translation();
            for side in [-3.7, 3.7] {
                assert_in_view("cactus arm", base + Vec3::X * side * cactus.radius);
            }
            assert_in_view("cactus top", base + Vec3::Y * cactus.height);
        }
        for m in &MESAS {
            for side in [-1.0, 1.0] {
                assert_in_view("mesa", Vec3::new(m.x + side * m.radius, m.height, m.z));
            }
        }
    }

    /// The skyline should be mountains all the way across, with sky above.
    #[test]
    fn mountains_span_the_horizon() {
        let camera = camera(ASPECT);
        let horizon = project(&camera, EYE + Vec3::NEG_Z * 1e6).1;
        for detail in &LEVELS {
            let mesh = &meshes(detail)[1];
            assert_eq!(mesh.name, "mountains");
            let points: Vec<_> = mesh.vertices.iter().map(|&p| project(&camera, p)).collect();
            assert!(points.iter().any(|p| p.0 < 0.0) && points.iter().any(|p| p.0 > 1.0));
            assert!(points.iter().all(|p| p.1 < 0.95), "{}", detail.name);
            // Look at the skyline in eight strips across the picture.
            for strip in 0..8 {
                let strip = strip as f32 / 8.0..(strip + 1) as f32 / 8.0;
                let top = points
                    .iter()
                    .filter(|p| strip.contains(&p.0))
                    .map(|p| p.1)
                    .fold(f32::MIN, f32::max);
                assert!(top > horizon + 0.02, "{}: gap at {strip:?}", detail.name);
            }
        }
    }

    /// The BVH must find exactly the same hits as testing every triangle, for
    /// camera rays and for rays from surfaces toward the sun.
    #[test]
    fn bvh_matches_linear_search() {
        for (detail, leaf_sizes, columns) in [
            (&LEVELS[0], &[1, 2, 4, 8, 16, 32][..], 40),
            (&LEVELS[1], &[4][..], 8),
        ] {
            let linear = scene(meshes(detail));
            let camera = camera(ASPECT);
            let sun = linear.lights[0].position;
            for &max_leaf in leaf_sizes {
                let tree = scene(
                    meshes(detail)
                        .into_iter()
                        .map(|m| m.with_bvh(max_leaf))
                        .collect(),
                );
                for i in 0..columns * columns {
                    let s = (i % columns) as f32 / (columns - 1) as f32;
                    let t = (i / columns) as f32 / (columns - 1) as f32;
                    let ray = camera.get_ray(s, t);
                    let expected = linear.hit(&ray, 1e-4, f32::INFINITY);
                    let found = tree.hit(&ray, 1e-4, f32::INFINITY);
                    let what = format!("{}, leaf {max_leaf}, ({s}, {t})", detail.name);
                    assert_eq!(expected.map(|h| h.t), found.map(|h| h.t), "{what}");
                    if let Some(hit) = expected {
                        assert_eq!(
                            linear.in_shadow(hit.point, hit.face_normal, sun),
                            tree.in_shadow(hit.point, hit.face_normal, sun),
                            "shadow at {what}"
                        );
                    }
                }
            }
        }
    }

    /// Aims one ray from the camera at each object and checks that nothing is
    /// in the way.
    #[test]
    fn every_object_is_visible() {
        for detail in &LEVELS[..2] {
            let meshes = meshes(detail);
            let first_hit = |target: Vec3| {
                let ray = Ray::new(EYE, target - EYE);
                meshes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| m.hit(&ray, 1e-4, f32::INFINITY).map(|h| (h.t, i)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, i)| i)
            };
            for (i, mesh) in meshes.iter().enumerate().skip(2) {
                // Aim near the top of mesas and cactuses, at the middle of balls.
                let height = match i - 2 {
                    i @ 0..2 => 0.8 * MESAS[i].height,
                    i @ 2..5 => 0.85 * CACTUSES[i - 2].2.height,
                    _ => 0.0,
                };
                let target = mesh.transform().translation() + Vec3::Y * height;
                assert_eq!(first_hit(target), Some(i), "{} {i} is hidden", mesh.name);
            }
        }
    }
}
