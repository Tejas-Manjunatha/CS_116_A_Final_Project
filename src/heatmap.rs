//! Heatmaps: color each pixel by how much work its camera ray took.
//!
//! The renderer with and without the BVH makes the same picture, so the pictures
//! cannot show what the BVH does. These can.

use crate::camera::Camera;
use crate::film::{Color, Film, GAMMA};
use crate::polymesh::{PolyMesh, TestCounts};
use glam::Vec3;

/// Number of tests done for the camera ray through each pixel.
pub struct Heatmap {
    width: u32,
    height: u32,
    counts: Vec<TestCounts>,
}

impl Heatmap {
    /// Traces one camera ray per pixel, the same way as `Scene::hit`, and counts
    /// the box and triangle tests. Shadow rays are not included.
    pub fn measure(meshes: &[PolyMesh], camera: &Camera, width: u32, height: u32) -> Self {
        let mut counts = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let s = (x as f32 + 0.5) / width as f32;
                let t = 1.0 - (y as f32 + 0.5) / height as f32;
                let ray = camera.get_ray(s, t);
                let mut count = TestCounts::default();
                let mut closest_t = f32::INFINITY;
                for mesh in meshes {
                    if let Some(t) = mesh.count_tests(&ray, 1e-4, closest_t, &mut count) {
                        closest_t = t;
                    }
                }
                counts.push(count);
            }
        }
        Self {
            width,
            height,
            counts,
        }
    }

    /// The same without a BVH. Every ray tests every triangle, so there is
    /// nothing to trace.
    pub fn without_bvh(triangles: usize, width: u32, height: u32) -> Self {
        let count = TestCounts {
            boxes: 0,
            triangles: triangles as u32,
        };
        Self {
            width,
            height,
            counts: vec![count; (width * height) as usize],
        }
    }

    /// Average number of (box, triangle) tests per ray.
    pub fn average(&self) -> (f64, f64) {
        let sum = |part: fn(&TestCounts) -> u32| -> f64 {
            let total: f64 = self.counts.iter().map(|c| part(c) as f64).sum();
            total / self.counts.len() as f64
        };
        (sum(|c| c.boxes), sum(|c| c.triangles))
    }

    /// Most tests of both kinds done for a single ray.
    pub fn highest(&self) -> u32 {
        self.counts.iter().map(|c| c.total()).max().unwrap_or(0)
    }

    /// Picture on a logarithmic scale: 1 test is black, and each step up in
    /// color multiplies the number of tests, up to `brightest`. Heatmaps with
    /// the same `brightest` can be compared directly.
    pub fn log_film(&self, brightest: u32) -> Film {
        self.film(|tests| (tests.max(1) as f32).ln() / (brightest.max(2) as f32).ln())
    }

    /// Picture on a plain scale from 0 to `brightest`, which shows more detail.
    pub fn linear_film(&self, brightest: u32) -> Film {
        self.film(|tests| tests as f32 / brightest.max(1) as f32)
    }

    fn film(&self, scale: impl Fn(u32) -> f32) -> Film {
        let mut film = Film::new(self.width, self.height);
        for (i, count) in self.counts.iter().enumerate() {
            let (x, y) = (i as u32 % self.width, i as u32 / self.width);
            film.set_pixel(x, y, heat_color(scale(count.total())));
        }
        film
    }
}

/// Black, purple, red, orange, pale yellow for 0 to 1. It gets steadily
/// brighter, so it also works in black and white. (Colors from matplotlib's
/// "inferno" scale, so charts can show a matching color bar.)
fn heat_color(value: f32) -> Color {
    const STOPS: [[u8; 3]; 9] = [
        [0, 0, 4],
        [31, 12, 72],
        [85, 15, 109],
        [136, 34, 106],
        [186, 54, 85],
        [227, 89, 51],
        [249, 140, 10],
        [249, 201, 50],
        [252, 255, 164],
    ];
    let position = value.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let index = (position as usize).min(STOPS.len() - 2);
    let stop = |i: usize| Vec3::from(STOPS[i].map(f32::from)) / 255.0;
    let color = stop(index).lerp(stop(index + 1), position - index as f32);
    // The film gamma encodes when saving, so undo that in advance.
    color.powf(GAMMA)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desert;

    #[test]
    fn bvh_does_fewer_tests_and_finds_the_same_hits() {
        let camera = desert::camera(4.0 / 3.0);
        let linear = desert::meshes(&desert::LEVELS[0]);
        let tree: Vec<_> = linear.iter().cloned().map(|m| m.with_bvh(4)).collect();
        let (width, height) = (16, 12);

        // Counting for real agrees with the shortcut.
        let counted = Heatmap::measure(&linear, &camera, width, height);
        let shortcut = Heatmap::without_bvh(1000, width, height);
        assert_eq!(counted.average(), shortcut.average());
        assert_eq!(counted.highest(), 1000);

        let (boxes, triangles) = Heatmap::measure(&tree, &camera, width, height).average();
        // At least the outer box of all 12 meshes.
        assert!(boxes >= 12.0);
        assert!(boxes + triangles < 100.0);
    }

    #[test]
    fn colors_get_steadily_brighter() {
        let brightness = |i: i32| {
            let c = heat_color(i as f32 / 100.0);
            0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
        };
        for i in 1..=100 {
            assert!(brightness(i) > brightness(i - 1));
        }
    }
}
