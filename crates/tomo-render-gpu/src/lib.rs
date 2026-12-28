// One-based layer and three UV pairs, shared by upload and ray hits.
const TILE_STRIDE: usize = 7;
const FINISH_SIDE: usize = 512;
const FINISH_BYTES: usize = FINISH_SIDE * FINISH_SIDE * 4;
#[cfg(any(test, target_arch = "wasm32"))]
mod field;
#[cfg(any(test, target_arch = "wasm32"))]
mod glass;
#[cfg(any(test, target_arch = "wasm32"))]
const SHADER: &str = include_str!("scene.wgsl");
#[cfg(target_arch = "wasm32")]
mod gpu;
#[test]
fn validate_shader() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
}

// Cosine-weighted sky irradiance. RGB is stored as sqrt(radiance / 8).
// Integrate only the incident hemisphere, including equirectangular solid angle.
#[cfg(any(test, target_arch = "wasm32"))]
fn skylight(width: usize, height: usize, data: &[u8]) -> [f32; 4] {
    if height == 1 {
        return [0.52, 0.62, 0.74, 1.];
    }
    let mut sum = [0f64; 3];
    let mut total = 0.;
    for y in (0..height / 2).step_by(4) {
        let angle = std::f64::consts::PI * (y as f64 + 0.5) / height as f64;
        let weight = angle.sin() * angle.cos();
        for x in (0..width).step_by(4) {
            let offset = 4 * (y * width + x);
            for c in 0..3 {
                sum[c] += weight * 8. * (f64::from(data[offset + c]) / 255.).powi(2);
            }
            total += weight;
        }
    }
    let rgb = sum.map(|v| (v / total) as f32);
    [rgb[0], rgb[1], rgb[2], 1.]
}
#[test]
fn ground_does_not_light_the_roof() {
    let mut pixels = [255; 8 * 8 * 4];
    pixels[..8 * 4 * 4].fill(0);
    assert_eq!(skylight(8, 8, &pixels), [0., 0., 0., 1.]);
    pixels.fill(255);
    assert_eq!(skylight(8, 8, &pixels), [8., 8., 8., 1.]);
}
pub mod trace;
