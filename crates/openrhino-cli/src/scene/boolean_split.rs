//! Certified narrow partition for the mutating CLI text command, separate
//! from the general CSG helper used by Blueprint evaluation and WireCut.
use openrhino_geom::{make_box, TriMesh, Vec3};

type Bounds = ([f32; 3], [f32; 3]);

fn exact_axis_box(mesh: &TriMesh) -> Option<Bounds> {
    if mesh.indices.len() != 36 || mesh.positions.len() < 8 || mesh.positions.len() > 36 {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for k in 0..3 {
            if !p[k].is_finite() {
                return None;
            }
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if (0..3).any(|k| lo[k] >= hi[k] || mesh.positions.iter().any(|p| p[k] != lo[k] && p[k] != hi[k])) {
        return None;
    }

    // With corners proven exactly, integer corner codes prove orientation
    // and coverage. Every face must contain two complementary, outward
    // triangles. No welding, epsilon, fill or orient fix is involved.
    let mut sides = [[None; 2]; 6];
    for tri in mesh.indices.chunks_exact(3) {
        let a = mesh.positions.get(tri[0] as usize)?;
        let b = mesh.positions.get(tri[1] as usize)?;
        let c = mesh.positions.get(tri[2] as usize)?;
        let k = (0..3).find(|&k| a[k] == b[k] && a[k] == c[k])?;
        let u = (k + 1) % 3;
        let v = (k + 2) % 3;
        let upper = a[k] == hi[k];
        let code = |p: &[f32; 3]| (i32::from(p[u] == hi[u]), i32::from(p[v] == hi[v]));
        let ((ax, ay), (bx, by), (cx, cy)) = (code(a), code(b), code(c));
        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if (upper && area <= 0) || (!upper && area >= 0) {
            return None;
        }
        let omitted = 6 - (ax + bx + cx) - 2 * (ay + by + cy);
        let slot = sides[2 * k + usize::from(upper)].iter_mut().find(|value| value.is_none())?;
        *slot = Some(omitted);
    }
    sides.iter().all(|side| matches!(side, [Some(a), Some(b)] if a + b == 3)).then_some((lo, hi))
}

fn build_piece(bounds: Bounds, source: &TriMesh, name: String) -> Option<TriMesh> {
    let lo = bounds.0.map(f64::from);
    let hi = bounds.1.map(f64::from);
    let size: [f64; 3] = std::array::from_fn(|k| hi[k] - lo[k]);
    let center: [f64; 3] = std::array::from_fn(|k| lo[k] + size[k] / 2.);
    let mut mesh = make_box(size[0], size[1], size[2], Vec3::new(center[0], center[1], center[2]));
    // Reject any f32 conversion that changes a boundary.
    if exact_axis_box(&mesh)? != bounds {
        return None;
    }
    mesh.name = name;
    mesh.layer = source.layer.clone();
    mesh.color = source.color;
    mesh.opacity = source.opacity;
    mesh.roughness = source.roughness;
    mesh.metalness = source.metalness;
    Some(mesh)
}

/// Prove an exact partition of one oriented rectangular solid into two
/// nonempty rectangular solids sharing only a single full cutting face.
pub(super) fn certified_box_split(a: &TriMesh, b: &TriMesh) -> Option<(TriMesh, TriMesh)> {
    let a_bounds = exact_axis_box(a)?;
    let b_bounds = exact_axis_box(b)?;
    let inside: Bounds = (
        std::array::from_fn(|k| a_bounds.0[k].max(b_bounds.0[k])),
        std::array::from_fn(|k| a_bounds.1[k].min(b_bounds.1[k])),
    );
    if (0..3).any(|k| inside.0[k] >= inside.1[k]) {
        return None;
    }
    let mut cut = (0..3).filter(|&k| inside.0[k] != a_bounds.0[k] || inside.1[k] != a_bounds.1[k]);
    let k = cut.next()?;
    if cut.next().is_some() {
        return None;
    }
    let mut outside = a_bounds;
    match (inside.0[k] != a_bounds.0[k], inside.1[k] != a_bounds.1[k]) {
        (true, false) => outside.1[k] = inside.0[k],
        (false, true) => outside.0[k] = inside.1[k],
        _ => return None,
    }
    let base = if a.name.trim().is_empty() { "BooleanSplit" } else { &a.name };
    Some((
        build_piece(outside, a, format!("{base}_difference"))?,
        build_piece(inside, a, format!("{base}_intersection"))?,
    ))
}
