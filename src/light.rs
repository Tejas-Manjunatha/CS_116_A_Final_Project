//! Light sources.

use crate::film::Color;
use glam::Vec3;

/// A point light. It casts hard shadows and does not fall off with distance.
#[derive(Debug, Clone, Copy)]
pub struct PointLight {
    pub position: Vec3,
    /// Color and brightness of the light.
    pub intensity: Color,
}

impl PointLight {
    pub fn new(position: Vec3, intensity: Color) -> Self {
        Self {
            position,
            intensity,
        }
    }
}
