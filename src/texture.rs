//! Texture: an image that gives a surface its diffuse color.

use crate::film::{Color, GAMMA};
use glam::{Vec2, Vec3};
use std::path::Path;

#[derive(Debug)]
pub struct Texture {
    width: usize,
    height: usize,
    /// Linear colors in image order: row by row, top row first.
    pixels: Vec<Color>,
}

impl Texture {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let path = path.as_ref();
        let img = image::open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .to_rgb8();
        // Image files are gamma encoded. The shader works in linear light and
        // the film encodes again when saving, so decode here to get the
        // picture's own colors back at the end.
        let pixels = img
            .pixels()
            .map(|p| (Vec3::from(p.0.map(f32::from)) / 255.0).powf(GAMMA))
            .collect();
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            pixels,
        })
    }

    /// Looks up the color at (u, v), where u runs left to right and v runs top
    /// to bottom, both from 0 to 1.
    ///
    /// Blends the four pixels around the point (bilinear filtering), so the
    /// picture does not look blocky up close. Left and right edges join up,
    /// because u goes all the way around the object; top and bottom do not.
    pub fn sample(&self, uv: Vec2) -> Color {
        // Pixel centers are at half-integers, hence the 0.5.
        let x = uv.x * self.width as f32 - 0.5;
        let y = uv.y * self.height as f32 - 0.5;
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let (x0, y0) = (x.floor() as i64, y.floor() as i64);

        let top = self.pixel(x0, y0).lerp(self.pixel(x0 + 1, y0), fx);
        let bottom = self.pixel(x0, y0 + 1).lerp(self.pixel(x0 + 1, y0 + 1), fx);
        top.lerp(bottom, fy)
    }

    /// Pixel (x, y), wrapping around in x and stopping at the edge in y.
    fn pixel(&self, x: i64, y: i64) -> Color {
        let x = x.rem_euclid(self.width as i64) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        self.pixels[y * self.width + x]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::new(1.0, 0.0, 0.0);
    const GREEN: Color = Color::new(0.0, 1.0, 0.0);
    const BLUE: Color = Color::new(0.0, 0.0, 1.0);

    /// 2x2 image: red, green on the top row; blue, white on the bottom row.
    fn tiny() -> Texture {
        Texture {
            width: 2,
            height: 2,
            pixels: vec![RED, GREEN, BLUE, Color::ONE],
        }
    }

    #[test]
    fn pixel_centers_return_exact_colors_top_row_first() {
        let t = tiny();
        assert_eq!(t.sample(Vec2::new(0.25, 0.25)), RED);
        assert_eq!(t.sample(Vec2::new(0.75, 0.25)), GREEN);
        assert_eq!(t.sample(Vec2::new(0.25, 0.75)), BLUE);
        assert_eq!(t.sample(Vec2::new(0.75, 0.75)), Color::ONE);
    }

    #[test]
    fn blends_between_pixels() {
        let c = tiny().sample(Vec2::new(0.5, 0.25));
        assert!(c.abs_diff_eq((RED + GREEN) / 2.0, 1e-6));
    }

    #[test]
    fn wraps_sideways_without_a_seam_but_not_vertically() {
        let t = tiny();
        let (left, right) = (
            t.sample(Vec2::new(0.0, 0.25)),
            t.sample(Vec2::new(1.0, 0.25)),
        );
        assert!(left.abs_diff_eq(right, 1e-6));
        assert!(left.abs_diff_eq((RED + GREEN) / 2.0, 1e-6));
        assert_eq!(t.sample(Vec2::new(0.25, 0.0)), RED);
        assert_eq!(t.sample(Vec2::new(0.25, 1.0)), BLUE);
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(Texture::load("assets/does_not_exist.jpg").is_err());
    }
}
