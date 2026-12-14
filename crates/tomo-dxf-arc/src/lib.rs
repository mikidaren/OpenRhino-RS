pub mod ocs;

pub const BULGE_SEGMENTS: usize = 16;

/// Tessellate a single LWPOLYLINE segment carrying an AutoCAD bulge.
///
/// The returned points start *after* `p0` and end exactly at `p1`, so callers
/// push `p0` once before appending these. A zero bulge collapses to just `p1`.
pub fn tessellate_bulge_segment(
    p0: [f64; 2],
    p1: [f64; 2],
    bulge: f64,
    z: f64,
    segments: usize,
) -> Vec<[f64; 3]> {
    let end = [p1[0], p1[1], z];
    if bulge.abs() < 1e-9 {
        return vec![end];
    }
    if segments == 0 {
        return vec![end];
    }

    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-12 {
        return vec![end];
    }

    // AutoCAD: bulge = tan(included_angle / 4).
    let sweep = 4.0 * bulge.atan();
    let half = sweep * 0.5;
    let tan_half = half.tan();

    if tan_half.abs() < 1e-12 {
        // Degenerate (near-full-circle) bulge: approximate with a chord.
        return vec![end];
    }

    let ux = dx / chord;
    let uy = dy / chord;
    // Left-hand normal of the p0 -> p1 chord. Signed `half` puts the center
    // on the left for CCW bulges and on the right for CW bulges.
    let nx = -uy;
    let ny = ux;
    let h = (chord * 0.5) / tan_half;

    let cx = (p0[0] + p1[0]) * 0.5 + h * nx;
    let cy = (p0[1] + p1[1]) * 0.5 + h * ny;
    let radius = (chord * 0.5) / half.sin().abs();
    let start_angle = (p0[1] - cy).atan2(p0[0] - cx);

    let steps = segments.max(1);
    let mut points = Vec::with_capacity(steps);
    for k in 1..=steps {
        let t = k as f64 / steps as f64;
        if k == steps {
            points.push(end);
        } else {
            let angle = start_angle + sweep * t;
            points.push([
                cx + radius * angle.cos(),
                cy + radius * angle.sin(),
                z,
            ]);
        }
    }
    points
}
