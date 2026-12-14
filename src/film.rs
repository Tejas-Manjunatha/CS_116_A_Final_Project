//! Film: a 2D grid of colors that can be written out as a PNG.

use glam::Vec3;
use image::{ImageResult, Rgb, RgbImage};
use std::path::Path;

/// RGB color with components in [0, 1].
pub type Color = Vec3;

pub struct Film {
    pub width: u32,
    pub height: u32,
    pixels: Vec<Color>,
}

impl Film {
    /// Creates a film filled with black.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![Color::ZERO; (width * height) as usize],
        }
    }

    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }

    fn index(&self, x: u32, y: u32) -> usize {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) out of bounds"
        );
        (y * self.width + x) as usize
    }

    /// Sets pixel (x, y); (0, 0) is the top-left.
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Color) {
        let i = self.index(x, y);
        self.pixels[i] = color;
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> Color {
        self.pixels[self.index(x, y)]
    }

    /// Number of pixels whose red, green or blue differs by more than
    /// `tolerance`. Both films must be the same size.
    pub fn different_pixels(&self, other: &Self, tolerance: f32) -> usize {
        assert_eq!((self.width, self.height), (other.width, other.height));
        let pairs = self.pixels.iter().zip(&other.pixels);
        pairs
            .filter(|(a, b)| !a.abs_diff_eq(**b, tolerance))
            .count()
    }

    /// Writes the film to an image file (format chosen from the extension, e.g. `.png`).
    /// Pixels hold linear light; they are gamma encoded on the way out.
    pub fn save<P: AsRef<Path>>(&self, path: P) -> ImageResult<()> {
        let mut img = RgbImage::new(self.width, self.height);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = to_rgb8(self.get_pixel(x, y));
        }
        img.save(path)
    }
}

pub const GAMMA: f32 = 2.2;

/// Converts a linear [0, 1] color to gamma-encoded 8-bit RGB, clamping
/// out-of-range values.
fn to_rgb8(c: Color) -> Rgb<u8> {
    let c = (c.clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / GAMMA) * 255.0).round();
    Rgb([c.x as u8, c.y as u8, c.z as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get_pixel() {
        let mut film = Film::new(4, 3);
        let red = Color::new(1.0, 0.0, 0.0);
        film.set_pixel(2, 1, red);
        assert_eq!(film.get_pixel(2, 1), red);
        assert_eq!(film.get_pixel(0, 0), Color::ZERO);
    }

    #[test]
    fn counts_different_pixels() {
        let (mut a, b) = (Film::new(4, 3), Film::new(4, 3));
        a.set_pixel(1, 2, Color::new(0.0, 0.5, 0.0));
        a.set_pixel(3, 0, Color::splat(0.001));
        assert_eq!(a.different_pixels(&b, 0.0), 2);
        assert_eq!(a.different_pixels(&b, 0.01), 1);
    }

    #[test]
    #[should_panic]
    fn out_of_bounds_panics() {
        let film = Film::new(4, 3);
        film.get_pixel(4, 0);
    }

    #[test]
    fn save_png_and_read_back() {
        let mut film = Film::new(4, 3);
        film.set_pixel(0, 0, Color::new(1.0, 0.0, 0.0));
        film.set_pixel(3, 0, Color::new(0.0, 1.0, 0.0));
        film.set_pixel(0, 2, Color::new(0.0, 0.0, 1.0));
        film.set_pixel(3, 2, Color::new(1.0, 1.0, 1.0));
        film.set_pixel(1, 1, Color::new(0.5, 2.0, -1.0)); // clamped

        let path = std::env::temp_dir().join("raytracer_film_test.png");
        film.save(&path).expect("failed to save png");

        let img = image::open(&path).expect("failed to open png").to_rgb8();
        assert_eq!(img.dimensions(), (4, 3));
        assert_eq!(img.get_pixel(0, 0), &Rgb([255, 0, 0]));
        assert_eq!(img.get_pixel(3, 0), &Rgb([0, 255, 0]));
        assert_eq!(img.get_pixel(0, 2), &Rgb([0, 0, 255]));
        assert_eq!(img.get_pixel(3, 2), &Rgb([255, 255, 255]));
        // 0.5 linear -> 0.5^(1/2.2) = 0.7297 -> 186 after gamma encoding.
        assert_eq!(img.get_pixel(1, 1), &Rgb([186, 255, 0]));
        assert_eq!(img.get_pixel(2, 1), &Rgb([0, 0, 0]));
        let _ = std::fs::remove_file(path);
    }
}
