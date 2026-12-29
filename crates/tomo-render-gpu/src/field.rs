//! A camera-independent, disposable surface cache for local light transport.
//! Input is the opaque prefix of the display stream, in world coordinates.
pub const SIDE: usize = 128;
type Point = [f32; 3];
pub struct Field {
    pub origin_scale: [f32; 4],
    pub texels: Vec<u8>,
}
fn lerp(a: Point, b: Point, t: f32) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn span(a: Point, b: Point) -> f32 {
    (0..3).map(|i| (b[i] - a[i]).abs()).fold(0., f32::max)
}
pub fn build(
    vertices: &[f32],
    runs: &[crate::instances::Run],
    masks: crate::trace::finish::Masks,
) -> Field {
    let mut texels = vec![0u8; 4 * SIDE.pow(3)];
    if vertices.is_empty() {
        return Field {
            origin_scale: [0.; 4],
            texels,
        };
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let prefix = runs
        .first()
        .map_or(vertices.len() / 12, |r| r.vertices.start);
    let mut batches = vec![(0..prefix, glam::Mat4::IDENTITY)];
    for run in runs {
        for &matrix in &run.matrices {
            batches.push((run.vertices.clone(), matrix));
        }
    }
    for (range, matrix) in &batches {
        for row in vertices[range.start * 12..range.end * 12].chunks_exact(12) {
            let v = matrix.transform_point3(glam::Vec3::from_slice(row));
            for i in 0..3 {
                min[i] = min[i].min(v[i]);
                max[i] = max[i].max(v[i]);
            }
        }
    }
    // Leave a black border for filtered queries outside the model.
    let scale = (SIDE - 4) as f32 / span(min, max).max(f32::EPSILON);
    let origin = min.map(|x| x - 2. / scale);
    for (range, matrix) in batches {
        for (offset, tri) in vertices[range.start * 12..range.end * 12]
            .chunks_exact(36)
            .enumerate()
        {
            let index = offset + range.start / 3;
            let point = |j: usize| -> Point {
                let world = matrix.transform_point3(glam::Vec3::from_slice(&tri[12 * j..]));
                std::array::from_fn(|i| ((world[i] - min[i]) * scale + 2.).min((SIDE - 2) as f32))
            };
            let p = [point(0), point(1), point(2)];
            // Sweep along the shortest edge. Thin mullions cost O(length) instead of O(area of bounds).
            let mut k = 0;
            for i in 1..3 {
                if span(p[i], p[(i + 1) % 3]) < span(p[k], p[(k + 1) % 3]) {
                    k = i;
                }
            }
            let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            let rows = (span(a, c).max(span(b, c)) * 1.5).ceil().max(1.) as usize;
            let rgba = [
                (tri[6] * 255.) as u8,
                (tri[7] * 255.) as u8,
                (tri[8] * 255.) as u8,
                255,
            ];
            for j in 0..=rows {
                let t = j as f32 / rows as f32;
                let start = lerp(a, c, t);
                let end = lerp(b, c, t);
                let steps = (span(start, end) * 1.5).ceil().max(1.) as usize;
                for s in 0..=steps {
                    let u = s as f32 / steps as f32;
                    let mut weights = glam::Vec3::ZERO;
                    weights[k] = (1. - u) * (1. - t);
                    weights[(k + 1) % 3] = u * (1. - t);
                    weights[(k + 2) % 3] = t;
                    if !masks.covers(index, weights) {
                        continue;
                    }
                    let [x, y, z] = lerp(start, end, u).map(|v| v as usize);
                    let idx = 4 * (x + SIDE * (y + SIDE * z));
                    texels[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        }
    }
    Field {
        origin_scale: [origin[0], origin[1], origin[2], scale],
        texels,
    }
}

#[test]
fn sloped_face_preserves_empty_space_and_world_placement() {
    let mut tri = [0.; 36];
    for (v, p) in tri
        .chunks_exact_mut(12)
        .zip([[10., -3., 4.], [14., -3., 4.], [10., 1., 8.]])
    {
        v[..3].copy_from_slice(&p);
        v[6] = 1.;
    }
    let field = build(&tri, &[], Default::default());
    assert_eq!(field.origin_scale[3], 31.);
    let pixel = |x, y, z| {
        let i: usize = 4 * (x + SIDE * (y + SIDE * z));
        &field.texels[i..i + 4]
    };
    assert_eq!(pixel(30usize, 30usize, 30usize), [255, 0, 0, 255]);
    assert_eq!(pixel(30usize, 30usize, 50usize), [0; 4]);
    assert_eq!(pixel(110usize, 110usize, 110usize), [0; 4]);
    assert_eq!(pixel(0usize, 0usize, 0usize), [0; 4]);
}
