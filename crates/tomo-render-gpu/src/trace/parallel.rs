//! Native workers borrow a single snapshot. Only completed strips leave the scope.
use super::Still;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;

#[derive(Clone, Copy)]
pub enum Pass<'a> {
    Color { spp: usize, denoise: bool },
    Guides { ids: &'a [u32], far: f32 },
}

pub struct Strip {
    pub first: usize,
    pub rows: usize,
    pub bytes: Vec<u8>,
}

pub fn workers() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1))
}

impl Still {
    /// Deliver in completion order on the calling thread. The receiver owns
    /// each strip and can stop the job by setting the shared cancellation flag.
    pub fn render_strips(
        &self,
        pass: Pass<'_>,
        limit: usize,
        cancel: &AtomicBool,
        mut deliver: impl FnMut(Strip),
    ) -> bool {
        let stopped = || cancel.load(Ordering::Relaxed);
        if stopped() {
            return false;
        }
        let height = match pass { Pass::Color { .. } => self.region[3], Pass::Guides { .. } => self.height };
        let count = limit.clamp(1, workers()).min(height);
        let rows = height.div_ceil(count.max(1)).clamp(1, 32);
        let next = AtomicUsize::new(0);
        let (tx, rx) = sync_channel(count);
        thread::scope(|scope| {
            for _ in 0..count {
                let tx = tx.clone();
                let next = &next;
                scope.spawn(move || {
                    while !stopped() {
                        let first = next.fetch_add(rows, Ordering::Relaxed);
                        if first >= height {
                            break;
                        }
                        let rows = rows.min(height - first);
                        let result = match pass {
                            Pass::Color { spp, denoise } => {
                                self.strip_until(first, rows, spp, denoise, stopped)
                            }
                            Pass::Guides { ids, far } => {
                                self.guides_until(first, rows, ids, far, stopped)
                            }
                        };
                        let Some(bytes) = result else { break };
                        if tx.send(Strip { first, rows, bytes }).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            for strip in rx {
                if stopped() {
                    break;
                }
                deliver(strip);
            }
        });
        !stopped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FINISH_BYTES, TILE_STRIDE};
    use glam::Mat4;
    use std::time::Instant;

    fn pavilion(width: usize, height: usize) -> Still {
        let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
        params.extend([
            0.,
            0.,
            -1.,
            1.,
            1.,
            width as f32,
            height as f32,
            0.,
            10.,
            0.,
            0.,
            1.,
        ]);
        let mut vertices = vec![];
        // Glass, textured wall, GLB mesh and a luminous strip with open sky around them.
        for (x, z, a) in [
            (-0.45, 0.5, 0.32),
            (-0.45, 1., 1.),
            (0.45, 1., 1.),
            (0., 0.2, 1.),
        ] {
            let w = if z == 0.2 { 0.08 } else { 0.46 };
            for (u, v) in [(-w, -0.9), (w, -0.9), (0., 0.95)] {
                vertices.extend([x + u, v, z, 0., 0., -1., 0.7, 0.8, 0.9, a, 0., 0.55]);
            }
        }
        let mut still = Still::new(&vertices, vec![130, 100, 90, 255], 1, &params);
        let mut tiles = vec![0.; 4 * TILE_STRIDE];
        for (i, layer) in [(1, 1.), (2, -1.)] {
            tiles[i * TILE_STRIDE..][..7].copy_from_slice(&[layer, 0., 0., 1., 0., 0.5, 1.]);
        }
        let mut atlas = vec![220; 2 * FINISH_BYTES];
        atlas[FINISH_BYTES..].fill(120);
        still.textures(tiles, atlas, 1);
        still.surface_detail(
            [170, 145, 130, 255].repeat(FINISH_BYTES / 4),
            vec![1., 0.65, 0.4, 0.45],
        );
        still.emission(vec![0., 0., 0., 0., 0., 0., 0., 0., 0., 2., 1., 0.2]);
        still.set_fixtures(&[
            0., 1., 0., 1., 0., 0., 1., 0., 0.4, 0.7, 0.2, 0., 0., 0., 8., 1.,
        ]);
        still.set_transparent(true);
        still
    }

    fn collect(still: &Still, pass: Pass<'_>, limit: usize) -> Vec<u8> {
        let stride = still.width
            * if matches!(pass, Pass::Color { .. }) {
                4
            } else {
                12
            };
        let mut frame = vec![0; stride * still.height];
        let mut seen = vec![false; still.height];
        assert!(
            still.render_strips(pass, limit, &AtomicBool::new(false), |strip| {
                let rows = strip.first..strip.first + strip.rows;
                assert!(!seen[rows.clone()].contains(&true));
                seen[rows.clone()].fill(true);
                frame[rows.start * stride..rows.end * stride].copy_from_slice(&strip.bytes);
            })
        );
        assert!(seen.iter().all(|s| *s));
        frame
    }

    #[test]
    fn region_matches_full_frame_including_denoise_halo_and_image_corners() {
        let mut still = pavilion(49, 39);
        for denoise in [true, false] {
            still.region = [0,0,49,39];
            let full = still.strip(0, 39, 4, denoise);
            for [x,y,w,h] in [[9,11,23,19],[0,0,2,3],[45,35,4,4]] {
                still.region = [x,y,w,h];
                let mut seen = 0;
                assert!(still.render_strips(Pass::Color {spp:4,denoise}, workers(),
                    &AtomicBool::new(false), |s| {
                        for (row, bytes) in s.bytes.chunks_exact(w*4).enumerate() {
                            let start = ((y+s.first+row)*49+x)*4;
                            assert_eq!(bytes, &full[start..start+w*4]);
                            seen += 1;
                        }
                    }));
                assert_eq!(seen,h);
            }
        }
    }

    #[test]
    fn uneven_strips_match_serial_reference_for_every_channel() {
        let still = pavilion(31, 37);
        let ids = [0x112233, 0x445566, 0x778899, 0xaabbcc];
        for denoise in [true, false] {
            let pass = Pass::Color { spp: 4, denoise };
            let reference: Vec<_> = (0..37)
                .step_by(7)
                .flat_map(|y| still.strip(y, 7.min(37 - y), 4, denoise))
                .collect();
            assert!(reference.chunks_exact(4).any(|v| v[3] == 0));
            assert_eq!(collect(&still, pass, workers()), reference);
        }
        let guides = Pass::Guides { ids: &ids, far: 4. };
        assert_eq!(
            collect(&still, guides, workers()),
            still.guides(0, 37, &ids, 4.)
        );
    }

    #[test]
    fn cancel_joins_workers_and_snapshot_can_render_again() {
        let still = pavilion(23, 45);
        let flag = AtomicBool::new(false);
        let pass = Pass::Color {
            spp: 2,
            denoise: true,
        };
        let mut calls = 0;
        assert!(!still.render_strips(pass, workers(), &flag, |_| {
            calls += 1;
            flag.store(true, Ordering::Relaxed);
        }));
        assert_eq!(calls, 1);
        assert!(!still.render_strips(pass, workers(), &flag, |_| unreachable!()));
        assert_eq!(
            collect(&still, pass, workers()),
            still.strip(0, 45, 2, true)
        );
    }

    #[test]
    #[ignore = "run with --release --ignored --nocapture"]
    fn time_shared_snapshot() {
        let still = pavilion(256, 192);
        let pass = Pass::Color {
            spp: 64,
            denoise: true,
        };
        let run = |n| {
            let start = Instant::now();
            let bytes = collect(&still, pass, n);
            eprintln!("{n} workers: {:?}", start.elapsed());
            bytes
        };
        assert_eq!(run(1), run(workers()));
    }
}
