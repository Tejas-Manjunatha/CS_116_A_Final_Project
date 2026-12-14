//! Builds the triangle meshes for everything in the desert: balls, cactuses,
//! mesas, and the land itself. How finely each one is divided is up to the
//! caller.

use crate::noise::noise;
use crate::polymesh::{PolyMesh, Triangle};
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Triangle whose normals will be filled in by `with_smooth_normals`.
fn triangle(vertices: [usize; 3]) -> Triangle {
    Triangle {
        vertices,
        normals: None,
    }
}

/// Ball of radius 1 centered at the origin: a point at the top, `bands` rows of
/// `segments` pieces, and a point at the bottom.
/// Has 2 * segments * (bands - 1) triangles.
pub fn ball(segments: usize, bands: usize) -> PolyMesh {
    let mut vertices = vec![Vec3::Y];
    for band in 1..bands {
        let theta = PI * band as f32 / bands as f32; // angle down from the top
        for segment in 0..segments {
            let alpha = TAU * segment as f32 / segments as f32; // angle around
            vertices.push(Vec3::new(
                theta.sin() * alpha.sin(),
                theta.cos(),
                theta.sin() * alpha.cos(),
            ));
        }
    }
    vertices.push(Vec3::NEG_Y);

    // On a unit sphere the normal at a point is the point itself, so the
    // normals use the same array and the same indices.
    let smooth = |vertices| Triangle {
        vertices,
        normals: Some(vertices),
    };
    let bottom = vertices.len() - 1;
    let ring = |band: usize, segment: usize| 1 + (band - 1) * segments + segment % segments;
    let mut triangles = Vec::new();
    for s in 0..segments {
        triangles.push(smooth([0, ring(1, s), ring(1, s + 1)]));
        for band in 1..bands - 1 {
            let (a, b) = (ring(band, s), ring(band, s + 1));
            let (c, d) = (ring(band + 1, s + 1), ring(band + 1, s));
            triangles.push(smooth([a, d, c]));
            triangles.push(smooth([a, c, b]));
        }
        triangles.push(smooth([bottom, ring(bands - 1, s + 1), ring(bands - 1, s)]));
    }
    PolyMesh::new("ball", vertices.clone(), vertices, triangles)
}

/// Triangles being collected into one mesh.
#[derive(Default)]
struct Builder {
    vertices: Vec<Vec3>,
    triangles: Vec<Triangle>,
}

impl Builder {
    /// Joins a stack of rings into a tube and closes the far end with a point.
    /// Each ring must have `segments` points, going counterclockwise when seen
    /// from the tip. Adds segments * (2 * rings - 1) triangles.
    fn add_tube(&mut self, rings: &[Vec<Vec3>], tip: Vec3) {
        let first = self.vertices.len();
        let segments = rings[0].len();
        self.vertices.extend(rings.iter().flatten());
        self.vertices.push(tip);

        let index = |ring: usize, s: usize| first + ring * segments + s % segments;
        let tip_index = first + rings.len() * segments;
        for s in 0..segments {
            for ring in 0..rings.len() - 1 {
                let (a, b) = (index(ring, s), index(ring, s + 1));
                let (c, d) = (index(ring + 1, s + 1), index(ring + 1, s));
                self.triangles.push(triangle([a, b, c]));
                self.triangles.push(triangle([a, c, d]));
            }
            let last = rings.len() - 1;
            self.triangles
                .push(triangle([index(last, s), index(last, s + 1), tip_index]));
        }
    }

    fn build(self, name: &str) -> PolyMesh {
        PolyMesh::new(name, self.vertices, vec![], self.triangles).with_smooth_normals()
    }
}

/// Arm of a saguaro: grows straight out from the trunk, bends, then grows up.
#[derive(Debug, Clone, Copy)]
pub struct Arm {
    /// Direction it leaves the trunk, in degrees around it. 0 is toward +x.
    pub angle: f32,
    /// Height on the trunk where it starts.
    pub height: f32,
    /// How far up it grows after the bend.
    pub length: f32,
}

/// Saguaro cactus, standing at the origin.
#[derive(Debug, Clone, Copy)]
pub struct Saguaro {
    pub height: f32,
    pub radius: f32,
    pub arms: [Arm; 2],
}

/// How finely a saguaro is divided.
#[derive(Debug, Clone, Copy)]
pub struct SaguaroDetail {
    /// Pieces around the trunk and arms.
    pub segments: usize,
    pub trunk_rings: usize,
    pub arm_rings: usize,
}

/// How far the trunk goes into the ground, so uneven ground leaves no gap.
const ROOT_DEPTH: f32 = 0.4;

/// One trunk and two arms.
pub fn saguaro(cactus: &Saguaro, detail: &SaguaroDetail) -> PolyMesh {
    let mut builder = Builder::default();
    let trunk = Limb {
        start: Vec3::NEG_Y * ROOT_DEPTH,
        outward: Vec3::X,
        out: 0.0,
        bend: 0.0,
        up: cactus.height + ROOT_DEPTH,
        radius: cactus.radius,
    };
    trunk.add_to(&mut builder, detail.segments, detail.trunk_rings);
    for arm in cactus.arms {
        let angle = arm.angle.to_radians();
        let limb = Limb {
            // Starts inside the trunk, which hides the open end.
            start: Vec3::Y * arm.height,
            outward: Vec3::new(angle.cos(), 0.0, angle.sin()),
            out: cactus.radius * 1.5,
            bend: cactus.radius * 1.5,
            up: arm.length,
            radius: cactus.radius * 0.68,
        };
        limb.add_to(&mut builder, detail.segments, detail.arm_rings);
    }
    builder.build("cactus")
}

/// Rounded tube that goes `out` sideways, turns upward along a quarter circle
/// of radius `bend`, then goes `up`.
struct Limb {
    start: Vec3,
    /// Horizontal unit vector.
    outward: Vec3,
    out: f32,
    bend: f32,
    up: f32,
    radius: f32,
}

impl Limb {
    /// Number of pleats running along a saguaro.
    const PLEATS: f32 = 12.0;
    /// Depth of the grooves between them, as a fraction of the radius.
    const GROOVE: f32 = 0.16;

    fn length(&self) -> f32 {
        self.out + self.bend * FRAC_PI_2 + self.up
    }

    /// Center line: position and unit direction at `distance` along the limb.
    fn center(&self, distance: f32) -> (Vec3, Vec3) {
        let bend_length = self.bend * FRAC_PI_2;
        if distance < self.out {
            (self.start + self.outward * distance, self.outward)
        } else if distance < self.out + bend_length {
            let angle = (distance - self.out) / self.bend;
            (
                self.start
                    + self.outward * (self.out + self.bend * angle.sin())
                    + Vec3::Y * self.bend * (1.0 - angle.cos()),
                self.outward * angle.cos() + Vec3::Y * angle.sin(),
            )
        } else {
            (
                self.start
                    + self.outward * (self.out + self.bend)
                    + Vec3::Y * (self.bend + distance - self.out - bend_length),
                Vec3::Y,
            )
        }
    }

    fn add_to(&self, builder: &mut Builder, segments: usize, rings: usize) {
        // The last bit, one radius long, is rounded off like half a ball.
        let straight = self.length() - self.radius;
        const STRAIGHT_SHARE: f32 = 0.75;
        // The limb stays in a vertical plane, so this is always perpendicular
        // to it and the rings never twist.
        let side = self.outward.cross(Vec3::Y);

        let rings: Vec<Vec<Vec3>> = (0..rings)
            .map(|ring| {
                let f = ring as f32 / rings as f32;
                let (distance, radius) = if f < STRAIGHT_SHARE {
                    (straight * f / STRAIGHT_SHARE, self.radius)
                } else {
                    let angle = FRAC_PI_2 * (f - STRAIGHT_SHARE) / (1.0 - STRAIGHT_SHARE);
                    (
                        straight + self.radius * angle.sin(),
                        self.radius * angle.cos(),
                    )
                };
                let (center, forward) = self.center(distance);
                let other = forward.cross(side);
                (0..segments)
                    .map(|s| {
                        let alpha = TAU * s as f32 / segments as f32;
                        let groove = 0.5 - 0.5 * (Self::PLEATS * alpha).cos();
                        let r = radius * (1.0 - Self::GROOVE * groove);
                        center + (side * alpha.cos() + other * alpha.sin()) * r
                    })
                    .collect()
            })
            .collect();
        builder.add_tube(&rings, self.center(self.length()).0);
    }
}

/// Flat-topped rock tower centered at the origin: a slope of rubble at the
/// bottom, then a cliff, then the top.
/// Has segments * (2 * rings - 1) triangles.
pub fn mesa(radius: f32, height: f32, seed: f32, segments: usize, rings: usize) -> PolyMesh {
    // Starts below the ground so there is no gap under it.
    let base = -0.1 * height;
    let rings: Vec<Vec<Vec3>> = (0..rings)
        .map(|ring| {
            let f = ring as f32 / rings as f32;
            // How far out and how high this ring is, from 0 to 1 (or a bit over).
            let (out, up) = if f < 0.3 {
                let t = f / 0.3;
                (1.7 - 0.62 * t, 0.42 * t)
            } else if f < 0.75 {
                let t = (f - 0.3) / 0.45;
                (1.08 - 0.08 * t, 0.42 + 0.58 * t)
            } else {
                (1.0 - (f - 0.75) / 0.25, 1.0)
            };
            (0..segments)
                .map(|s| {
                    // Clockwise around y, which is counterclockwise from above.
                    let alpha = -TAU * s as f32 / segments as f32;
                    let (x, z) = (alpha.cos(), alpha.sin());
                    // An uneven outline, with gullies cut into the sides.
                    let outline = 0.75 + 0.5 * noise(1.6 * x + seed, 1.6 * z + seed);
                    let gullies = 0.12 * noise(9.0 * x - seed, 9.0 * z + 3.0 * up);
                    let r = radius * out * (outline - gullies);
                    Vec3::new(r * x, base + (height - base) * up, r * z)
                })
                .collect()
        })
        .collect();
    let mut builder = Builder::default();
    builder.add_tube(&rings, Vec3::Y * height);
    builder.build("mesa")
}

/// Part of the land, seen from `eye` looking toward -z.
///
/// The grid is fan shaped: it gets wider with distance, like the camera's view,
/// so no triangles are spent on land that is out of sight.
#[derive(Debug, Clone, Copy)]
pub struct Fan {
    pub eye: Vec3,
    /// Distances from the eye where the grid starts and ends.
    pub near: f32,
    pub far: f32,
    /// Half the grid's width divided by the distance.
    pub spread: f32,
}

impl Fan {
    /// Distance from the eye to a row, where `row` goes from 0 (nearest) to 1.
    ///
    /// Rows are close together near the camera, where small details are
    /// visible, and spread out in the distance. Evenly spaced powers of the
    /// distance do this: -1 would space the rows evenly in the image, and 0
    /// would make each row the same factor farther than the last.
    pub fn row_distance(&self, row: f32) -> f32 {
        const POWER: f32 = -0.6;
        let (near, far) = (self.near.powf(POWER), self.far.powf(POWER));
        (near + row * (far - near)).powf(1.0 / POWER)
    }
}

/// Land following `height(x, z)`. Has 2 * columns * rows triangles.
pub fn land(
    name: &str,
    fan: &Fan,
    columns: usize,
    rows: usize,
    height: impl Fn(f32, f32) -> f32,
) -> PolyMesh {
    let mut builder = Builder::default();
    for row in 0..=rows {
        let distance = fan.row_distance(row as f32 / rows as f32);
        for column in 0..=columns {
            let across = 2.0 * column as f32 / columns as f32 - 1.0;
            let x = fan.eye.x + across * fan.spread * distance;
            let z = fan.eye.z - distance;
            builder.vertices.push(Vec3::new(x, height(x, z), z));
        }
    }
    let index = |row: usize, column: usize| row * (columns + 1) + column;
    for row in 0..rows {
        for column in 0..columns {
            let (a, b) = (index(row, column), index(row, column + 1));
            let (c, d) = (index(row + 1, column + 1), index(row + 1, column));
            builder.triangles.push(triangle([a, b, c]));
            builder.triangles.push(triangle([a, c, d]));
        }
    }
    builder.build(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ray::Ray;
    use crate::shape::Shape;

    /// Checks that each triangle has some area and faces the way `outward` says.
    fn assert_faces_outward(mesh: &PolyMesh, outward: impl Fn(Vec3) -> Vec3) {
        for ([a, b, c], _) in mesh.iter_triangles() {
            let face = (b - a).cross(c - a);
            let middle = (a + b + c) / 3.0;
            assert!(face.length() > 0.0, "{} has an empty triangle", mesh.name);
            assert!(
                face.dot(outward(middle)) > 0.0,
                "{} is inside out at {middle}",
                mesh.name
            );
        }
    }

    #[test]
    fn ball_is_round_and_faces_outward() {
        let mesh = ball(16, 9);
        assert_eq!(mesh.triangles.len(), 2 * 16 * 8);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| (v.length() - 1.0).abs() < 1e-5)
        );
        assert_faces_outward(&mesh, |p| p);
    }

    #[test]
    fn limb_bends_from_sideways_to_up_and_faces_outward() {
        let limb = Limb {
            start: Vec3::new(0.0, 1.0, 0.0),
            outward: Vec3::new(0.6, 0.0, 0.8),
            out: 0.5,
            bend: 0.5,
            up: 2.0,
            radius: 0.25,
        };
        assert_eq!(limb.center(0.0), (limb.start, limb.outward));
        let (end, direction) = limb.center(limb.length());
        assert_eq!(direction, Vec3::Y);
        assert!(end.abs_diff_eq(limb.start + limb.outward + Vec3::Y * 2.5, 1e-5));

        let mut builder = Builder::default();
        limb.add_to(&mut builder, 48, 40);
        let mesh = builder.build("limb");
        assert_eq!(mesh.triangles.len(), 48 * 79);
        assert_faces_outward(&mesh, |p| {
            // Away from the closest point on the center line.
            let closest = (0..=200)
                .map(|i| {
                    limb.center((limb.length() - limb.radius) * i as f32 / 200.0)
                        .0
                })
                .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                .unwrap();
            p - closest
        });
    }

    #[test]
    fn mesa_has_a_flat_top_and_faces_outward() {
        let mesh = mesa(10.0, 20.0, 1.0, 40, 24);
        assert_eq!(mesh.triangles.len(), 40 * 47);
        let top = mesh.vertices.iter().map(|v| v.y).fold(f32::MIN, f32::max);
        assert!((top - 20.0).abs() < 1e-3);
        // Away from a point low on the axis, which works for sides and top.
        assert_faces_outward(&mesh, |p| p - Vec3::Y * p.y.min(19.0));
    }

    /// Fires rays straight at points along the edges between land triangles,
    /// where a crack would let them through.
    #[test]
    fn no_cracks_between_triangles() {
        let fan = Fan {
            eye: Vec3::new(0.0, 1.9, 6.5),
            near: 2.5,
            far: 400.0,
            spread: 0.75,
        };
        let (columns, rows) = (16, 24);
        let mesh = land("land", &fan, columns, rows, |x, z| 0.3 * noise(x, z));
        assert_faces_outward(&mesh, |_| Vec3::Y);
        let index = |row: usize, column: usize| row * (columns + 1) + column;
        let offset = Vec3::new(1.3, 4.7, 2.9);
        for row in 1..rows - 1 {
            for column in 1..columns - 1 {
                let a = mesh.vertices[index(row, column)];
                for other in [
                    index(row, column + 1),
                    index(row + 1, column),
                    index(row + 1, column + 1),
                ] {
                    for i in 0..10 {
                        let target = a.lerp(mesh.vertices[other], i as f32 / 10.0);
                        let ray = Ray::new(target + offset, -offset);
                        assert!(
                            mesh.hit(&ray, 1e-4, f32::INFINITY).is_some(),
                            "ray at {target} slipped through"
                        );
                    }
                }
            }
        }
    }
}
