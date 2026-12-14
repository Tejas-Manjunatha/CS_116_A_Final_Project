//! Render loops: fire camera rays through each pixel and shade what they hit.

use crate::camera::Camera;
use crate::film::{Color, Film};
use crate::scene::Scene;
use rayon::ThreadPool;
use rayon::prelude::*;
use std::sync::Mutex;

/// Width and height of a tile in pixels.
const TILE_SIZE: u32 = 16;

/// Color of pixel (x, y) in a `width` x `height` image.
///
/// The pixel is split into a `samples_per_side` x `samples_per_side` grid with
/// one ray through each cell, and the results are averaged (anti-aliasing).
/// `samples_per_side = 1` fires a single ray through the pixel center.
fn pixel_color(
    scene: &Scene,
    camera: &Camera,
    (x, y): (u32, u32),
    (width, height): (u32, u32),
    samples_per_side: u32,
) -> Color {
    let n = samples_per_side.max(1);
    let mut sum = Color::ZERO;
    for sy in 0..n {
        for sx in 0..n {
            // Image rows go top-to-bottom while the viewplane t coordinate goes
            // bottom-to-top, so flip t.
            let s = (x as f32 + (sx as f32 + 0.5) / n as f32) / width as f32;
            let t = 1.0 - (y as f32 + (sy as f32 + 0.5) / n as f32) / height as f32;
            sum += scene.trace(&camera.get_ray(s, t));
        }
    }
    sum / (n * n) as f32
}

/// Renders one pixel after another on a single thread (the original way).
pub fn render(scene: &Scene, camera: &Camera, film: &mut Film, samples_per_side: u32) {
    let size = (film.width, film.height);
    for y in 0..film.height {
        for x in 0..film.width {
            let color = pixel_color(scene, camera, (x, y), size, samples_per_side);
            film.set_pixel(x, y, color);
        }
    }
}

/// Renders the same image as `render`, split into 16x16 pixel tiles that are
/// shared out among the threads in `pool`.
///
/// Some tiles take far longer than others: a patch of sky is quick, a cactus is
/// not. So tiles are not divided up in advance. Rayon gives each thread a pile
/// of tiles, and a thread that finishes its pile takes tiles from another's
/// (work stealing), which keeps every thread busy until the end.
pub fn render_tiles(
    scene: &Scene,
    camera: &Camera,
    film: &mut Film,
    samples_per_side: u32,
    pool: &ThreadPool,
) {
    let size = (film.width, film.height);
    // Upper left corner of each tile.
    let tiles: Vec<(u32, u32)> = (0..size.1)
        .step_by(TILE_SIZE as usize)
        .flat_map(|y| (0..size.0).step_by(TILE_SIZE as usize).map(move |x| (x, y)))
        .collect();

    // Only one thread may change the film at a time, so it needs a lock. Each
    // thread works out a whole tile first and holds the lock just long enough to
    // copy it in, so threads almost never wait for each other.
    let film = Mutex::new(film);
    pool.install(|| {
        // A maximum length of 1 allows tiles to be taken one at a time.
        tiles.par_iter().with_max_len(1).for_each(|&(left, top)| {
            // Tiles on the right and bottom edges may be cut short.
            let right = (left + TILE_SIZE).min(size.0);
            let bottom = (top + TILE_SIZE).min(size.1);
            let pixels = || (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y)));

            let colors: Vec<Color> = pixels()
                .map(|pixel| pixel_color(scene, camera, pixel, size, samples_per_side))
                .collect();

            let mut film = film.lock().unwrap();
            for ((x, y), color) in pixels().zip(colors) {
                film.set_pixel(x, y, color);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;
    use crate::scene::Sky;
    use crate::sphere::Sphere;
    use glam::Vec3;

    const RED: Color = Color::new(1.0, 0.0, 0.0);
    const GREEN: Color = Color::new(0.0, 1.0, 0.0);
    const BG: Color = Color::ZERO;

    fn test_scene() -> Scene {
        // Sphere straight ahead plus a sphere on the +x side, which must land
        // on the right half of the image (catches a mirrored basis). No lights
        // and full ambient, so hits shade to exactly their diffuse color.
        Scene {
            shapes: vec![
                Box::new(Sphere::new(
                    Vec3::new(0.0, 0.0, -5.0),
                    0.5,
                    Material::lambert(RED),
                )),
                Box::new(Sphere::new(
                    Vec3::new(2.0, 0.0, -5.0),
                    0.5,
                    Material::lambert(GREEN),
                )),
            ],
            lights: vec![],
            ambient_above: Color::ONE,
            ambient_below: Color::ONE,
            sky: Sky::solid(BG),
        }
    }

    #[test]
    fn render_centers_sphere_and_keeps_orientation() {
        let mut film = Film::new(64, 48);
        let cam = Camera::new(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, film.aspect());
        render(&test_scene(), &cam, &mut film, 1);
        assert_eq!(film.get_pixel(32, 24), RED);
        assert!((32..64).any(|x| film.get_pixel(x, 24) == GREEN));
        assert!(!(0..32).any(|x| film.get_pixel(x, 24) == GREEN));
        assert_eq!(film.get_pixel(0, 0), BG);
    }

    #[test]
    fn supersampling_blends_edge_pixels() {
        let mut film = Film::new(64, 48);
        let cam = Camera::new(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, film.aspect());
        render(&test_scene(), &cam, &mut film, 4);
        // Interior and background pixels are unchanged...
        assert!(film.get_pixel(32, 24).abs_diff_eq(RED, 1e-6));
        assert_eq!(film.get_pixel(0, 0), BG);
        // ...and some pixel on the red sphere's edge is a partial blend.
        let partial = (0..32)
            .map(|x| film.get_pixel(x, 24).x)
            .any(|r| r > 0.0 && r < 1.0);
        assert!(partial, "expected an anti-aliased edge pixel");
    }

    #[test]
    fn tiles_match_the_single_threaded_image() {
        // Sizes that do and do not divide evenly into tiles, and one smaller
        // than a single tile.
        for (width, height) in [(64, 48), (50, 35), (7, 5)] {
            let cam = Camera::new(
                Vec3::ZERO,
                Vec3::NEG_Z,
                Vec3::Y,
                60.0,
                width as f32 / height as f32,
            );
            let mut expected = Film::new(width, height);
            render(&test_scene(), &cam, &mut expected, 2);
            for threads in [1, 3, 8] {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .unwrap();
                let mut film = Film::new(width, height);
                render_tiles(&test_scene(), &cam, &mut film, 2, &pool);
                assert_eq!(
                    film.different_pixels(&expected, 0.0),
                    0,
                    "{threads} threads"
                );
            }
        }
    }
}
