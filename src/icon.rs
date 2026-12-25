//! Built-in icon, drawn in code so no image has to be stored or loaded.
//! build.rs uses this file too, for the icon of the exe.

/// Whether the centre of cell (x, y) lies in the rounded rectangle [left, top, right, bottom].
fn in_box(x: i32, y: i32, [left, top, right, bottom]: [i32; 4], radius: i32) -> bool {
    if x < left || x >= right || y < top || y >= bottom {
        return false;
    }
    // Doubled coordinates keep cell centres whole numbers.
    let past = |v: i32, low: i32, high: i32| (2 * (low + radius) - v).max(v - 2 * (high - radius)).max(0);
    let (dx, dy) = (past(2 * x + 1, left, right), past(2 * y + 1, top, bottom));
    dx * dx + dy * dy <= 4 * radius * radius
}

/// Colour at a point of a 64x64 bin, or None where it is transparent.
/// All edges are multiples of 4, so lines are exactly one sharp pixel at 16x16.
fn colour_at(x: i32, y: i32, level: i32, light: bool) -> Option<u32> {
    let handle = y < 12 && in_box(x, y, [22, 4, 42, 20], 5) && !in_box(x, y, [26, 8, 38, 20], 2);
    let lid = in_box(x, y, [6, 12, 58, 16], 2);
    let body = y >= 16 && in_box(x, y, [12, 4, 52, 60], 8) && !in_box(x, y, [16, 4, 48, 56], 4);
    if handle || lid || body {
        return Some(if light { 0x1B1B1B } else { 0xFFFFFF });
    }
    if in_box(x, y, [20, 52 - level * 8, 44, 52], 2) {
        return Some(match (level, light) {
            (4, true) => 0xC42B1C,
            (4, false) => 0xFF7B72,
            (_, true) => 0x0067C0,
            (_, false) => 0x4CC2FF,
        });
    }
    None
}

/// Draws an n x n icon as 0xAARRGGBB pixels, top row first.
/// level: 0 = empty, 1 = 25%, 2 = 50%, 3 = 75%, 4 = full. light: for a light background
pub fn draw(pixels: &mut [u32], n: usize, level: i32, light: bool) {
    for (i, pixel) in pixels[..n * n].iter_mut().enumerate() {
        // 4x4 samples per pixel give smooth edges.
        let (mut hits, mut r, mut g, mut b) = (0, 0, 0, 0);
        for s in 0..16 {
            let x = ((i % n * 4 + s % 4) * 2 + 1) * 64 / (n * 8);
            let y = ((i / n * 4 + s / 4) * 2 + 1) * 64 / (n * 8);
            if let Some(c) = colour_at(x as i32, y as i32, level, light) {
                hits += 1;
                r += c >> 16;
                g += c >> 8 & 255;
                b += c & 255;
            }
        }
        *pixel = if hits == 0 { 0 } else { (hits * 255 / 16) << 24 | (r / hits) << 16 | (g / hits) << 8 | b / hits };
    }
}
