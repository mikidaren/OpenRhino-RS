use crate::instances::Run;
use glam::{Mat4, Vec3};
use std::ops::Range;
use wgpu::{util::DeviceExt, *};

pub struct Draws {
    transforms: Buffer,
    draws: Vec<Draw>,
    pub has_proxy: bool,
}

struct Draw {
    vertices: Range<u32>,
    proxy: Option<Range<u32>>,
    offset: u64,
    count: u32,
}

impl Draws {
    pub fn new(device: &Device, solid: u32, runs: &[Run], stream: &mut Vec<f32>) -> Self {
        let mut matrices = Vec::from(Mat4::IDENTITY.to_cols_array());
        let mut draws = vec![];
        let prefix = runs.first().map_or(solid, |r| r.vertices.start as u32);
        if prefix > 0 {
            draws.push(Draw {
                vertices: 0..prefix,
                proxy: None,
                offset: 0,
                count: 1,
            });
        }
        for run in runs {
            let vertices = run.vertices.start as u32..run.vertices.end as u32;
            draws.push(Draw {
                vertices,
                proxy: run.proxy.then(|| append_box(stream, run)),
                offset: matrices.len() as u64 * 4,
                count: run.matrices.len() as u32,
            });
            for m in &run.matrices {
                matrices.extend(m.to_cols_array());
            }
        }
        let transforms = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Asset placements"),
            contents: bytemuck::cast_slice(&matrices),
            usage: BufferUsages::VERTEX,
        });
        Self {
            transforms,
            draws,
            has_proxy: runs.iter().any(|r| r.proxy),
        }
    }
    pub fn identity(&self, pass: &mut RenderPass<'_>) {
        pass.set_vertex_buffer(1, self.transforms.slice(..));
    }
    pub fn opaque(&self, pass: &mut RenderPass<'_>, moving: bool) {
        for draw in &self.draws {
            pass.set_vertex_buffer(1, self.transforms.slice(draw.offset..));
            let range = if moving {
                draw.proxy.as_ref().unwrap_or(&draw.vertices)
            } else {
                &draw.vertices
            };
            pass.draw(range.clone(), 0..draw.count);
        }
    }
}

// One local box per heavy primitive, resident alongside the static stream.
fn append_box(stream: &mut Vec<f32>, run: &Run) -> Range<u32> {
    let start = (stream.len() / 22) as u32;
    let rows = &stream[run.vertices.start * 22..run.vertices.end * 22];
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for row in rows.chunks_exact(22) {
        let p = Vec3::from_slice(row);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let tint = Vec3::from_slice(&rows[6..]);
    for i in 0..3 {
        for side in [0, 1] {
            let mut n = Vec3::ZERO;
            n[i] = if side == 0 { -1. } else { 1. };
            for corner in [0, 1, 3, 0, 3, 2] {
                let mut p = lo;
                p[i] = [lo, hi][side][i];
                for j in 0..2 {
                    let k = (i + 1 + j) % 3;
                    if corner & (1 << j) != 0 {
                        p[k] = hi[k];
                    }
                }
                stream.extend(p.to_array());
                stream.extend(n.to_array());
                stream.extend(tint.to_array());
                stream.extend([1., 0., 0.8]);
                stream.extend([0.; 10]);
            }
        }
    }
    start..start + 36
}
