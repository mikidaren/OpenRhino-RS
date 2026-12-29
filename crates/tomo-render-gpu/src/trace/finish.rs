// Match the repeat sampler on the sRGB array. Decode before interpolation,
// including the footprint that straddles the last and first texel.
use crate::FINISH_SIDE as SIDE;
use glam::Vec3;
use std::sync::LazyLock;

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let x = i as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
});

fn axis(x: f32) -> (usize, usize, f32) {
    let p = x.rem_euclid(1.) * SIDE as f32 - 0.5;
    let start = p.floor();
    let i = (start as isize).rem_euclid(SIDE as isize) as usize;
    (i, (i + 1) % SIDE, p - start)
}

pub(super) fn sample(layer: &[u8], u: f32, v: f32) -> Vec3 {
    filtered(layer, u, v, &LINEAR)
}

pub(super) fn linear_data(layer: &[u8], u: f32, v: f32) -> Vec3 {
    static DATA: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|i| i as f32 / 255.));
    filtered(layer, u, v, &DATA)
}

fn filtered(layer: &[u8], u: f32, v: f32, linear: &[f32; 256]) -> Vec3 {
    let (x, right, tx) = axis(u);
    let (y, below, ty) = axis(v);
    let texel = |x, y| {
        let i: usize = 4 * (y * SIDE + x);
        Vec3::new(
            linear[layer[i] as usize],
            linear[layer[i + 1] as usize],
            linear[layer[i + 2] as usize],
        )
    };
    let row = |y| texel(x, y).lerp(texel(right, y), tx);
    row(y).lerp(row(below), ty)
}

#[test]
fn blends_in_linear_light_at_both_seams_without_crossing_layers() {
    let mut layer = vec![0; crate::FINISH_BYTES];
    layer[0] = 255;
    layer[4 * (SIDE - 1) + 1] = 255;
    layer[4 * SIDE * (SIDE - 1) + 2] = 255;
    layer[crate::FINISH_BYTES - 4] = 128;
    let h = 0.5 / SIDE as f32;
    assert_eq!(sample(&layer, h, h), Vec3::X);
    assert_eq!(sample(&layer, -h, h), Vec3::Y);
    assert_eq!(sample(&layer, h, -h), Vec3::Z);
    assert_eq!(sample(&layer, 0., h), Vec3::new(0.5, 0.5, 0.));
    // The opposite corner contributes 25% of sRGB 128 decoded to linear light.
    let corner = Vec3::new((1. + 0.2158605) / 4., 0.25, 0.25);
    for (u, v) in [(0., 0.), (2., -3.), (-7., 1.)] {
        assert!(sample(&layer, u, v).distance(corner) < 1e-6);
    }
}

pub(super) fn uv_wrap(coordinate: f32, mode: f32) -> f32 {
        let half_texel = 0.5 / crate::FINISH_SIDE as f32;
        if mode == 1. {
            coordinate.clamp(half_texel, 1. - half_texel)
        } else if mode == 2. {
            (1. - (coordinate.rem_euclid(2.) - 1.).abs()).clamp(half_texel, 1. - half_texel)
        } else {
            coordinate
        }
    }

#[derive(Default, Clone, Copy)]
pub(crate) struct Masks<'a> {
    pub tiles: &'a [f32],
    pub maps: &'a [u8],
    pub finishes: &'a [u8],
}

impl Masks<'_> {
    pub fn covers(self, index: usize, weights: Vec3) -> bool {
        if self.tiles.is_empty() { return true; }
        let t = &self.tiles[index * crate::TILE_STRIDE..];
        if t[9] == 0. { return true; }
        let factor = weights.dot(Vec3::from_slice(&t[10..]));
        if t[0] == 0. { return factor >= t[9]; }
        let layer = if t[0] > 0. {
            let offset = (t[0] as usize - 1) * crate::FINISH_BYTES;
            let Some(layer) = self.finishes.get(offset..offset+crate::FINISH_BYTES) else { return factor >= t[9] };
            layer
        } else {
            &self.maps[((-t[0]) as usize - 1) * crate::FINISH_BYTES..]
        };
        let (x, right, tx) = axis(uv_wrap(weights.dot(Vec3::new(t[1], t[3], t[5])), t[7]));
        let v = weights.dot(Vec3::new(t[2], t[4], t[6]));
        let (y, bottom, ty) = axis(if t[0] > 0. { -v } else { uv_wrap(v, t[8]) });
        factor * alpha(layer, (x, right, tx), (y, bottom, ty)) >= t[9]
    }
}

pub(super) fn metal(layer: &[u8], u: f32, v: f32) -> f32 {
    ((alpha(layer, axis(u), axis(v)) * 255. - 128.) / 127.).clamp(0., 1.)
}

fn alpha(layer: &[u8], (x, right, tx): (usize,usize,f32), (y, bottom, ty): (usize,usize,f32)) -> f32 {
    let pixel = |i, j| layer[4 * (j * SIDE + i) + 3] as f32 / 255.;
    let row = |j| pixel(x,j) * (1. - tx) + pixel(right,j) * tx;
    row(y) * (1. - ty) + row(bottom) * ty
}
