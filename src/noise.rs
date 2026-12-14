//! Random but repeatable patterns, used to give the land its natural shapes.

/// 0 below `low`, 1 above `high`, and a smooth S-curve in between.
pub fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth random bumps in [0, 1]: random values at whole-number grid points,
/// blended in between (value noise). Always the same for the same input.
pub fn noise(x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    // S-curve blending, so there are no creases along the grid lines.
    let (fx, fy) = (smoothstep(0.0, 1.0, x - x0), smoothstep(0.0, 1.0, y - y0));
    let value = |dx: i32, dy: i32| random(x0 as i32 + dx, y0 as i32 + dy);
    let near = value(0, 0) + fx * (value(1, 0) - value(0, 0));
    let far = value(0, 1) + fx * (value(1, 1) - value(0, 1));
    near + fy * (far - near)
}

/// Sharp crests with smaller crests on top, in [0, 1]. Folding the noise at its
/// middle value turns smooth bumps into creased ridges.
pub fn ridges(x: f32, y: f32, layers: usize) -> f32 {
    let (mut sum, mut total) = (0.0, 0.0);
    let (mut size, mut scale) = (1.0, 1.0);
    for layer in 0..layers {
        let offset = 17.3 * layer as f32; // so the layers do not line up
        let n = noise(x * scale + offset, y * scale - offset);
        let ridge = 1.0 - (2.0 * n - 1.0).abs();
        sum += size * ridge * ridge;
        total += size;
        // Each layer is half the size and twice as fine.
        size *= 0.5;
        scale *= 2.0;
    }
    sum / total
}

/// Distance-like value that is 0 on the borders between random cells and grows
/// toward their middles (Worley noise). The borders look like cracked mud.
pub fn cell_border(x: f32, y: f32) -> f32 {
    let (cell_x, cell_y) = (x.floor() as i32, y.floor() as i32);
    let (mut nearest, mut second) = (f32::INFINITY, f32::INFINITY);
    // Every cell has one random point. Find the two closest to (x, y).
    for i in cell_x - 1..=cell_x + 1 {
        for j in cell_y - 1..=cell_y + 1 {
            let point_x = i as f32 + random(i, j);
            let point_y = j as f32 + random(i.wrapping_add(1000), j.wrapping_sub(1000));
            let distance = (x - point_x).hypot(y - point_y);
            if distance < nearest {
                second = nearest;
                nearest = distance;
            } else if distance < second {
                second = distance;
            }
        }
    }
    second - nearest // equal distances means (x, y) is on a border
}

/// Scrambles a grid point into a number in [0, 1).
fn random(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_smooth_and_in_range() {
        for i in 0..2000 {
            let (x, y) = (i as f32 * 0.037 - 30.0, i as f32 * 0.051 - 50.0);
            for pattern in [noise, |x, y| ridges(x, y, 4)] {
                assert!((0.0..=1.0).contains(&pattern(x, y)));
                assert!((pattern(x + 0.001, y) - pattern(x, y)).abs() < 0.05);
            }
            assert!(cell_border(x, y) >= 0.0);
            assert!((cell_border(x + 0.001, y) - cell_border(x, y)).abs() < 0.01);
        }
    }
}
