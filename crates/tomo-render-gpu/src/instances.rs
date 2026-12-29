//! Packed runs follow the ordinary opaque prefix and precede sorted glass.
//! The same vertex indices address UVs, material labels and cutout masks.
use glam::Mat4;
use std::ops::Range;

pub struct Run {
    pub vertices: Range<usize>,
    pub matrices: Vec<Mat4>,
    #[cfg(target_arch = "wasm32")]
    pub proxy: bool,
}

pub fn runs(mut data: &[f32]) -> impl Iterator<Item = Run> + '_ {
    std::iter::from_fn(move || {
        if data.is_empty() {
            return None;
        }
        let start = data[0] as usize;
        let end = 4 + data[2] as usize * 16;
        let run = Run {
            vertices: start..start + data[1] as usize,
            matrices: data[4..end]
                .chunks_exact(16)
                .map(Mat4::from_cols_slice)
                .collect(),
            #[cfg(target_arch = "wasm32")]
            proxy: data[3] != 0.,
        };
        data = &data[end..];
        Some(run)
    })
}
