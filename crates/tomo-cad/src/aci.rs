//! Deterministic AutoCAD Color Index (ACI 0..=255) palette.
//!
//! ACI 1..=9 are the classic named CAD colors, 10..=249 form a hue wheel
//! (24 hues x 10 lightness/saturation steps) and 250..=255 are a grayscale
//! ramp. AutoCAD stores a *negative* ACI to mark an OFF/frozen layer; all
//! lookups therefore use the magnitude of the index.

/// Convert HSV (hue in degrees, saturation and value in 0.0..=1.0) to RGB.
fn hsv_to_rgb(h_deg: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let q = |t: f64| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [q(r), q(g), q(b)]
}

/// Look up the RGB triplet for an AutoCAD Color Index.
///
/// Negative indices (OFF layers) are resolved by their magnitude. Index 0
/// (BYBLOCK) and anything outside 0..=255 renders as black.
pub fn aci_to_rgb(aci: i32) -> [u8; 3] {
    let i = aci.unsigned_abs() as usize;
    match i {
        0 => [0, 0, 0],
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        // White / light gray tuned for a dark CAD viewport.
        7 => [230, 234, 240],
        8 => [128, 128, 128],
        9 => [192, 192, 192],
        10..=249 => {
            let n = i - 10;
            let band = n / 10; // 0..=23 -> hue steps of 15 degrees
            let step = n % 10; // 0..=9
            let hue = band as f64 * 15.0;
            let (s, v) = match step {
                0 => (1.0, 1.0),
                1..=4 => (1.0 - 0.2 * step as f64, 1.0),
                _ => (1.0, 1.0 - 0.2 * (step - 4) as f64),
            };
            hsv_to_rgb(hue, s, v)
        }
        250..=255 => {
            let g = (51.0 + (i - 250) as f64 * (204.0 / 5.0)).round() as u8;
            [g, g, g]
        }
        _ => [0, 0, 0],
    }
}

/// Return the `#RRGGBB` hex representation of an ACI color.
pub fn aci_to_hex(aci: i32) -> String {
    let [r, g, b] = aci_to_rgb(aci);
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

/// Find the ACI index in 1..=255 whose RGB value is closest to `rgb`
/// (nearest neighbor by squared Euclidean distance).
pub fn rgb_to_aci(rgb: [u8; 3]) -> i32 {
    let mut best = 1i32;
    let mut best_dist = u64::MAX;
    for aci in 1i32..=255 {
        let [r, g, b] = aci_to_rgb(aci);
        let dr = i32::from(r) - i32::from(rgb[0]);
        let dg = i32::from(g) - i32::from(rgb[1]);
        let db = i32::from(b) - i32::from(rgb[2]);
        let dist = (dr * dr + dg * dg + db * db) as u64;
        if dist < best_dist {
            best_dist = dist;
            best = aci;
        }
        if best_dist == 0 {
            break;
        }
    }
    best
}

/// Decode a DXF group 420 true-color value (`0xRRGGBB`) into RGB bytes.
pub fn truecolor_to_rgb(code420: i32) -> [u8; 3] {
    let value = code420 as u32;
    [
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    ]
}
