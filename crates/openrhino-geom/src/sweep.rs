//! Rectangular beams and sweeps, plus capped section lofts.
//!
//! These constructors build watertight, outward-oriented [`TriMesh`]
//! solids for architectural / structural members: a (possibly tapered)
//! rectangular beam between two points, a rectangular section swept
//! along an arbitrary 3D curve with rotation-minimizing
//! parallel-transport frames, and a loft through a sequence of
//! section curves.

use crate::curve::effective_points;
use crate::mesh::TriMesh;
use crate::{Curve, GeomError, Vec3};

fn invalid(message: &str) -> GeomError {
    GeomError::InvalidGeometry(message.to_string())
}

fn is_finite(point: Vec3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

/// Area-weighted polygon normal (Newell-style sum of edge crosses).
fn polygon_normal(points: &[Vec3]) -> Vec3 {
    let mut normal = Vec3::zero();
    if points.len() < 3 {
        return normal;
    }
    for i in 0..points.len() {
        normal = normal + points[i].cross(points[(i + 1) % points.len()]);
    }
    normal
}

/// Any unit vector perpendicular to `tangent`.
fn arbitrary_perpendicular(tangent: Vec3) -> Vec3 {
    let helper = if tangent.dot(Vec3::unit_z()).abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let perp = helper.cross(tangent).normalize();
    if perp == Vec3::zero() {
        Vec3::unit_x()
    } else {
        perp
    }
}

fn resolve_end_dimension(value: f64, fallback: f64) -> Result<f64, GeomError> {
    if value > 0.0 && value.is_finite() {
        Ok(value)
    } else if value <= 0.0 {
        Ok(fallback)
    } else {
        Err(invalid("beam end dimensions must be positive, <= 0, or finite"))
    }
}

/// Builds a watertight 6-face (12-triangle) rectangular box-beam from
/// `start` to `end`, optionally tapered: the `start` cross-section is
/// `width` (side) by `depth` (up) and the `end` cross-section is
/// `end_width` by `end_depth`. Non-positive end dimensions fall back
/// to `width` / `depth` (a straight beam).
///
/// The local frame is `(tangent, side, up)` with world Z as the
/// up-hint, falling back to world X when the tangent is nearly
/// vertical. Triangle winding is outward and normals are crisp
/// (flat-shaded) with all 12 bounding edges.
pub fn beam_between(
    start: Vec3,
    end: Vec3,
    width: f64,
    depth: f64,
    end_width: f64,
    end_depth: f64,
) -> Result<TriMesh, GeomError> {
    if !is_finite(start) || !is_finite(end) {
        return Err(invalid("beam endpoints must be finite"));
    }
    if !width.is_finite() || width <= 0.0 || !depth.is_finite() || depth <= 0.0 {
        return Err(invalid("beam width and depth must be positive and finite"));
    }
    let end_width = resolve_end_dimension(end_width, width)?;
    let end_depth = resolve_end_dimension(end_depth, depth)?;
    let axis = end - start;
    let length = axis.length();
    if !length.is_finite() || length < 1e-12 {
        return Err(invalid("beam endpoints must be distinct"));
    }
    let tangent = axis.scale(1.0 / length);
    let up_hint = if tangent.dot(Vec3::unit_z()).abs() > 0.9 {
        Vec3::unit_x()
    } else {
        Vec3::unit_z()
    };
    let side = up_hint.cross(tangent).normalize();
    let up = tangent.cross(side);

    // Ring order is counter-clockwise in the (side, up) plane, whose
    // normal is `side x up = tangent`.
    let corners = |center: Vec3, section_width: f64, section_depth: f64| {
        let hw = section_width * 0.5;
        let hd = section_depth * 0.5;
        [
            center - side.scale(hw) - up.scale(hd),
            center + side.scale(hw) - up.scale(hd),
            center + side.scale(hw) + up.scale(hd),
            center - side.scale(hw) + up.scale(hd),
        ]
    };
    let c = corners(start, width, depth);
    let e = corners(end, end_width, end_depth);

    let mut mesh = TriMesh::new("Beam");
    // Side faces, outward winding (bottom, right, top, left).
    mesh.add_quad(c[0], c[1], e[1], e[0]);
    mesh.add_quad(c[1], c[2], e[2], e[1]);
    mesh.add_quad(c[2], c[3], e[3], e[2]);
    mesh.add_quad(c[3], c[0], e[0], e[3]);
    // End caps: start faces `-tangent`, end faces `+tangent`.
    mesh.add_quad(c[0], c[3], c[2], c[1]);
    mesh.add_quad(e[0], e[1], e[2], e[3]);

    for i in 0..4 {
        let next = (i + 1) % 4;
        mesh.add_edge(c[i], c[next]);
        mesh.add_edge(e[i], e[next]);
        mesh.add_edge(c[i], e[i]);
    }
    mesh.compute_flat_normals();
    Ok(mesh)
}

/// Drops consecutive (and, for closed curves, wrap-around) points
/// that coincide within `1e-12` so station tangents stay well defined.
fn dedupe_consecutive(points: &[Vec3], closed: bool) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
    for &point in points {
        let duplicate = out.last().is_some_and(|last: &Vec3| last.distance(point) <= 1e-12);
        if !duplicate {
            out.push(point);
        }
    }
    if closed {
        while out.len() > 1
            && out.first().is_some_and(|first| first.distance(*out.last().unwrap()) <= 1e-12)
        {
            out.pop();
        }
    }
    out
}

/// Sweeps a rectangular `width` (side) by `depth` (up) cross-section
/// along any 3D `curve` (open or closed) using rotation-minimizing
/// parallel-transport frames seeded from `up_hint`. A zero hint
/// defaults to world Z; a hint parallel to the initial tangent falls
/// back to an arbitrary perpendicular. Open sweeps get watertight
/// end caps, closed sweeps wrap seamlessly, and winding is outward.
pub fn sweep_rect_along_curve(
    curve: &Curve,
    width: f64,
    depth: f64,
    up_hint: Vec3,
) -> Result<TriMesh, GeomError> {
    if !width.is_finite() || width <= 0.0 || !depth.is_finite() || depth <= 0.0 {
        return Err(invalid("sweep width and depth must be positive and finite"));
    }
    if !is_finite(up_hint) {
        return Err(invalid("sweep up hint must be finite"));
    }
    let raw = effective_points(&curve.points, curve.closed);
    if raw.is_empty() || raw.iter().any(|p| !is_finite(*p)) {
        return Err(invalid("sweep curve points must be finite and non-empty"));
    }
    let spine = dedupe_consecutive(&raw, curve.closed);
    let closed_loop = curve.closed && spine.len() >= 3;
    if curve.closed && !closed_loop {
        return Err(invalid("closed sweep curve needs at least 3 distinct points"));
    }
    if spine.len() < 2 {
        return Err(invalid("sweep curve needs at least 2 distinct points"));
    }
    let count = spine.len();
    let total_length: f64 = (0..count - 1)
        .map(|i| spine[i].distance(spine[i + 1]))
        .sum::<f64>()
        + if closed_loop {
            spine[count - 1].distance(spine[0])
        } else {
            0.0
        };
    if !total_length.is_finite() || total_length < 1e-12 {
        return Err(invalid("sweep curve must have positive length"));
    }

    // Tangents (central differences, wrapped for closed loops).
    let mut tangents: Vec<Vec3> = Vec::with_capacity(count);
    for i in 0..count {
        let prev = if closed_loop {
            spine[(i + count - 1) % count]
        } else {
            spine[i.saturating_sub(1)]
        };
        let next = if closed_loop {
            spine[(i + 1) % count]
        } else {
            spine[(i + 1).min(count - 1)]
        };
        let mut tangent = (next - prev).normalize();
        if tangent == Vec3::zero() {
            tangent = tangents.last().copied().unwrap_or_else(|| Vec3::unit_z());
        }
        tangents.push(tangent);
    }

    // Parallel-transport frames seeded from `up_hint`, keeping the
    // right-handed convention `side x up = tangent`.
    let seed_hint = if up_hint.length() < 1e-12 {
        Vec3::unit_z()
    } else {
        up_hint.normalize()
    };
    let projected = seed_hint - tangents[0].scale(seed_hint.dot(tangents[0]));
    let up0 = if projected.length() > 1e-12 {
        projected.normalize()
    } else {
        arbitrary_perpendicular(tangents[0])
    };
    let side0 = up0.cross(tangents[0]).normalize();
    let mut sides: Vec<Vec3> = vec![side0];
    let mut ups: Vec<Vec3> = vec![tangents[0].cross(side0)];
    for i in 1..count {
        let (prev_t, curr_t) = (tangents[i - 1], tangents[i]);
        let axis = prev_t.cross(curr_t);
        let sin = axis.length();
        let cos = prev_t.dot(curr_t).clamp(-1.0, 1.0);
        let prev_side = sides[i - 1];
        let transported = if sin > 1e-8 {
            prev_side.rotate_axis(axis, sin.atan2(cos))
        } else {
            prev_side
        };
        let orthogonal = transported - curr_t.scale(transported.dot(curr_t));
        let side = if orthogonal.length() > 1e-8 {
            orthogonal.normalize()
        } else {
            arbitrary_perpendicular(curr_t)
        };
        sides.push(side);
        ups.push(curr_t.cross(side));
    }

    // Rectangular station rings in the beam corner order.
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(count);
    for i in 0..count {
        let (side, up) = (sides[i], ups[i]);
        rings.push(vec![
            spine[i] - side.scale(hw) - up.scale(hd),
            spine[i] + side.scale(hw) - up.scale(hd),
            spine[i] + side.scale(hw) + up.scale(hd),
            spine[i] - side.scale(hw) + up.scale(hd),
        ]);
    }

    let station_steps: Vec<(usize, usize)> = if closed_loop {
        (0..count).map(|i| (i, (i + 1) % count)).collect()
    } else {
        (0..count - 1).map(|i| (i, i + 1)).collect()
    };

    let mut mesh = TriMesh::new("Sweep");
    for &(s, t) in &station_steps {
        for j in 0..4 {
            let next = (j + 1) % 4;
            mesh.add_quad(rings[s][j], rings[s][next], rings[t][next], rings[t][j]);
        }
    }
    if !closed_loop {
        let last = count - 1;
        mesh.add_quad(rings[0][0], rings[0][3], rings[0][2], rings[0][1]);
        mesh.add_quad(rings[last][0], rings[last][1], rings[last][2], rings[last][3]);
    }

    for &(s, t) in &station_steps {
        for j in 0..4 {
            mesh.add_edge(rings[s][j], rings[t][j]);
        }
    }
    for ring in &rings {
        for j in 0..4 {
            mesh.add_edge(ring[j], ring[(j + 1) % 4]);
        }
    }

    mesh.compute_flat_normals();
    Ok(mesh)
}

/// Fan-triangulates a closed ring around its centroid. `flip`
/// reverses the winding (used for the opposite cap).
fn add_cap_fan(mesh: &mut TriMesh, ring: &[Vec3], flip: bool) {
    if ring.len() < 3 {
        return;
    }
    let center = ring
        .iter()
        .fold(Vec3::zero(), |acc, p| acc + *p)
        .scale(1.0 / ring.len() as f64);
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        if flip {
            mesh.add_triangle(center, b, a);
        } else {
            mesh.add_triangle(center, a, b);
        }
    }
}

/// Lofts through a sequence of section curves. Sections of equal
/// point count correspond by index (preserving e.g. rectangle
/// corners exactly); differing counts are resampled by arc length to
/// a common count first. All sections must be consistently open (a
/// sheet, caps are not applicable) or closed (a solid, with watertight
/// fan end caps when `cap_ends` is true). Winding is outward.
pub fn loft_sections(sections: &[Curve], cap_ends: bool) -> Result<TriMesh, GeomError> {
    if sections.len() < 2 {
        return Err(invalid("loft needs at least two sections"));
    }
    for section in sections {
        if section.points.is_empty() || section.points.iter().any(|p| !is_finite(*p)) {
            return Err(invalid("loft section points must be finite and non-empty"));
        }
    }
    let all_closed = sections.iter().all(|c| c.closed);
    let any_closed = sections.iter().any(|c| c.closed);
    if all_closed != any_closed {
        return Err(invalid("loft sections must be all open or all closed"));
    }

    let raw_rings: Vec<Vec<Vec3>> = sections
        .iter()
        .map(|c| effective_points(&c.points, c.closed))
        .collect();
    for ring in &raw_rings {
        if all_closed && ring.len() < 3 {
            return Err(invalid("closed loft sections need at least 3 points"));
        }
        if !all_closed && ring.len() < 2 {
            return Err(invalid("open loft sections need at least 2 points"));
        }
    }

    let uniform_count = raw_rings.iter().all(|ring| ring.len() == raw_rings[0].len());
    let rings: Vec<Vec<Vec3>> = if uniform_count {
        raw_rings
    } else {
        let target = raw_rings.iter().map(|ring| ring.len()).max().unwrap_or(0);
        sections.iter().map(|c| c.sample(target)).collect()
    };
    let target = rings[0].len();
    if target == 0 || rings.iter().any(|ring| ring.len() != target) {
        return Err(invalid("loft sections could not be resampled to a common count"));
    }

    let centroid = |ring: &[Vec3]| {
        ring.iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / ring.len() as f64)
    };
    let flip = if all_closed {
        let first_normal = polygon_normal(&rings[0]);
        if first_normal.length() < 1e-12 {
            return Err(invalid("first loft section is degenerate"));
        }
        let loft_dir = centroid(&rings[rings.len() - 1]) - centroid(&rings[0]);
        if loft_dir.length() < 1e-12 {
            return Err(invalid("loft first and last sections coincide"));
        }
        first_normal.dot(loft_dir) < 0.0
    } else {
        false
    };

    let pairs: Vec<(usize, usize)> = if all_closed {
        (0..target).map(|i| (i, (i + 1) % target)).collect()
    } else {
        (0..target - 1).map(|i| (i, i + 1)).collect()
    };

    let mut mesh = TriMesh::new("Loft");
    for band in 0..rings.len() - 1 {
        for &(i, j) in &pairs {
            let (a, b, c, d) = (
                rings[band][i],
                rings[band][j],
                rings[band + 1][j],
                rings[band + 1][i],
            );
            if flip {
                mesh.add_quad(a, d, c, b);
            } else {
                mesh.add_quad(a, b, c, d);
            }
        }
    }

    if all_closed && cap_ends {
        let bottom = &rings[0];
        let top = &rings[rings.len() - 1];
        if flip {
            add_cap_fan(&mut mesh, bottom, false);
            add_cap_fan(&mut mesh, top, true);
        } else {
            add_cap_fan(&mut mesh, bottom, true);
            add_cap_fan(&mut mesh, top, false);
        }
    }

    for ring in &rings {
        for &(i, j) in &pairs {
            mesh.add_edge(ring[i], ring[j]);
        }
    }
    for band in 0..rings.len() - 1 {
        for k in 0..target {
            mesh.add_edge(rings[band][k], rings[band + 1][k]);
        }
    }

    mesh.compute_flat_normals();
    if mesh.indices.is_empty() {
        return Err(invalid("loft produced no triangles"));
    }
    Ok(mesh)
}

/// Alias for [`loft_sections`] emphasising the capped-solid use case.
pub fn loft_curves_capped(sections: &[Curve], cap_ends: bool) -> Result<TriMesh, GeomError> {
    loft_sections(sections, cap_ends)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveKind, Plane};

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        approx(actual.x, expected.x, tol);
        approx(actual.y, expected.y, tol);
        approx(actual.z, expected.z, tol);
    }

    fn signed_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn assert_unit_normals(mesh: &TriMesh) {
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
    }

    #[test]
    fn beam_box_volume_and_fallback_end_size() {
        let mesh = beam_between(
            Vec3::zero(),
            Vec3::new(10.0, 0.0, 0.0),
            2.0,
            3.0,
            0.0,
            0.0,
        )
        .unwrap();
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.edges.len(), 24);
        approx(signed_volume(&mesh), 60.0, 1e-5);
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(0.0, -1.0, -1.5), 1e-6);
        vec_approx(bbox.max, Vec3::new(10.0, 1.0, 1.5), 1e-6);
        assert_unit_normals(&mesh);

        // Negative end dimensions fall back to width / depth as well.
        let fallback = beam_between(
            Vec3::zero(),
            Vec3::new(10.0, 0.0, 0.0),
            2.0,
            3.0,
            -2.0,
            -3.0,
        )
        .unwrap();
        approx(signed_volume(&fallback), 60.0, 1e-5);
    }

    #[test]
    fn beam_tapered_frustum_vertical_tilted_and_diagonal() {
        // Vertical tapered frustum: L=6, A1=4, A2=1.
        let vertical = beam_between(
            Vec3::zero(),
            Vec3::new(0.0, 0.0, 6.0),
            2.0,
            2.0,
            1.0,
            1.0,
        )
        .unwrap();
        approx(signed_volume(&vertical), 6.0 / 3.0 * (4.0 + 1.0 + 2.0), 1e-5);
        let bbox = vertical.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -1.0, 0.0), 1e-6);
        vec_approx(bbox.max, Vec3::new(1.0, 1.0, 6.0), 1e-6);

        // Tilted beam (45 degrees in XZ): L = sqrt(200), area 3.
        let tilted = beam_between(
            Vec3::zero(),
            Vec3::new(10.0, 0.0, 10.0),
            1.5,
            2.0,
            0.0,
            0.0,
        )
        .unwrap();
        approx(signed_volume(&tilted), 200f64.sqrt() * 3.0, 1e-3);
        assert_unit_normals(&tilted);

        // Diagonal beam: |(3,4,12)| = 13, area 2.
        let diagonal = beam_between(
            Vec3::zero(),
            Vec3::new(3.0, 4.0, 12.0),
            2.0,
            1.0,
            0.0,
            0.0,
        )
        .unwrap();
        approx(signed_volume(&diagonal), 26.0, 1e-3);
        assert_unit_normals(&diagonal);

        assert!(beam_between(Vec3::zero(), Vec3::zero(), 1.0, 1.0, 0.0, 0.0).is_err());
        assert!(beam_between(Vec3::zero(), Vec3::unit_x(), 0.0, 1.0, 0.0, 0.0).is_err());
        assert!(beam_between(
            Vec3::zero(),
            Vec3::unit_x(),
            1.0,
            f64::NAN,
            0.0,
            0.0
        )
        .is_err());
    }

    #[test]
    fn plane_curves_and_polyline() {
        let polyline = Curve::from_polyline(
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(3.0, 0.0, 0.0),
                Vec3::new(3.0, 4.0, 0.0),
            ],
            false,
        );
        assert_eq!(polyline.kind, CurveKind::Polyline);
        assert!(!polyline.closed);
        approx(polyline.length(), 7.0, 1e-9);

        // A duplicated closing point is dropped for closed loops.
        let triangle = Curve::from_polyline(
            vec![
                Vec3::zero(),
                Vec3::unit_x(),
                Vec3::unit_y(),
                Vec3::zero(),
            ],
            true,
        );
        assert!(triangle.closed);
        assert_eq!(triangle.points.len(), 3);

        // Vertical XZ arc: y == 0 everywhere, peak z == radius.
        let arc = Curve::arc_on_plane(Plane::xz(), 3.0, 0.0, 180.0, 32).unwrap();
        assert_eq!(arc.kind, CurveKind::Arc);
        assert_eq!(arc.points.len(), 33);
        for point in &arc.points {
            approx(point.y, 0.0, 1e-9);
        }
        vec_approx(arc.points[0], Vec3::new(3.0, 0.0, 0.0), 1e-9);
        vec_approx(arc.points[32], Vec3::new(-3.0, 0.0, 0.0), 1e-9);
        let peak = arc
            .points
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
        approx(peak, 3.0, 1e-9);

        let circle = Curve::circle_on_plane(Plane::xy(), 2.0, 8).unwrap();
        assert!(circle.closed);
        assert_eq!(circle.points.len(), 8);
        vec_approx(circle.bounding_box().min, Vec3::new(-2.0, -2.0, 0.0), 1e-6);
        vec_approx(circle.bounding_box().max, Vec3::new(2.0, 2.0, 0.0), 1e-6);

        let rect = Curve::rectangle_on_plane(Plane::xz(), 4.0, 2.0).unwrap();
        vec_approx(rect.points[0], Vec3::new(-2.0, 0.0, -1.0), 1e-9);
        vec_approx(rect.points[2], Vec3::new(2.0, 0.0, 1.0), 1e-9);
        approx(rect.length(), 12.0, 1e-9);

        assert!(Curve::arc_on_plane(Plane::xy(), 0.0, 0.0, 90.0, 8).is_err());
        assert!(Curve::circle_on_plane(Plane::xy(), 1.0, 2).is_err());
        assert!(Curve::rectangle_on_plane(Plane::xy(), 0.0, 1.0).is_err());

        // A facade plane built from an explicit origin/normal works too.
        let facade = Plane::from_origin_normal(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        let facade_rect = Curve::rectangle_on_plane(facade, 4.0, 2.0).unwrap();
        for point in &facade_rect.points {
            approx(point.y, 5.0, 1e-9);
        }
    }

    #[test]
    fn rotate_axis_vec_curve_and_mesh() {
        vec_approx(
            Vec3::unit_y().rotate_axis(Vec3::unit_x(), std::f64::consts::FRAC_PI_2),
            Vec3::unit_z(),
            1e-9,
        );
        // 120 degrees about (1,1,1) cycles the coordinate axes.
        vec_approx(
            Vec3::unit_x().rotate_axis(Vec3::new(1.0, 1.0, 1.0), 2.0 * std::f64::consts::PI / 3.0),
            Vec3::unit_y(),
            1e-9,
        );
        let unchanged = Vec3::new(1.0, 2.0, 3.0);
        vec_approx(
            unchanged.rotate_axis(Vec3::new(1e-13, 0.0, 0.0), 1.0),
            unchanged,
            1e-12,
        );

        let line = Curve::line(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 2.0, 0.0));
        let rotated = line.rotate_axis(Vec3::new(0.0, 1.0, 0.0), Vec3::unit_x(), 90.0);
        assert_eq!(rotated.kind, CurveKind::Line);
        vec_approx(rotated.points[0], Vec3::new(0.0, 1.0, 0.0), 1e-9);
        vec_approx(rotated.points[1], Vec3::new(0.0, 1.0, 1.0), 1e-9);

        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 1.0),
        );
        mesh.compute_flat_normals();
        mesh.rotate_axis(Vec3::zero(), Vec3::unit_x(), 90.0);
        vec_approx(Vec3::from_f32(mesh.positions[0]), Vec3::new(0.0, 0.0, 1.0), 1e-6);
        vec_approx(Vec3::from_f32(mesh.positions[1]), Vec3::new(1.0, 0.0, 1.0), 1e-6);
        vec_approx(
            Vec3::from_f32(mesh.positions[2]),
            Vec3::new(0.0, -1.0, 1.0),
            1e-6,
        );
        // Original face normal (0,-1,0) rotates to (0,0,-1).
        vec_approx(Vec3::from_f32(mesh.normals[0]), Vec3::new(0.0, 0.0, -1.0), 1e-6);
        assert_unit_normals(&mesh);

        let before = mesh.positions.clone();
        mesh.rotate_axis(Vec3::zero(), Vec3::zero(), 45.0);
        assert_eq!(mesh.positions, before);
    }

    #[test]
    fn nurbs_from_points_and_sweep_vertical_arch() {
        let control = vec![
            Vec3::new(-5.0, 0.0, 0.0),
            Vec3::new(-5.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, 7.0),
            Vec3::new(5.0, 0.0, 5.0),
            Vec3::new(5.0, 0.0, 0.0),
        ];
        let arch = Curve::nurbs_from_points(control.clone(), false, 33).unwrap();
        assert_eq!(arch.kind, CurveKind::Nurbs);
        assert_eq!(arch.points.len(), 33);
        vec_approx(arch.points[0], control[0], 1e-9);
        vec_approx(arch.points[32], control[4], 1e-9);
        for point in &arch.points {
            approx(point.y, 0.0, 1e-9);
        }
        let peak = arch
            .points
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(peak > 5.5 && peak < 7.0, "arch peak {peak}");

        // Width lies in the arch plane, depth (0.5) out of plane.
        let mesh = sweep_rect_along_curve(&arch, 1.0, 0.5, Vec3::unit_y()).unwrap();
        let volume = signed_volume(&mesh);
        assert!(volume > 5.0 && volume < 12.0, "sweep volume {volume}");
        let bbox = mesh.bounding_box();
        approx(bbox.min.y, -0.25, 1e-6);
        approx(bbox.max.y, 0.25, 1e-6);
        assert!(bbox.min.x < -5.0 && bbox.max.x > 5.0, "bbox {bbox:?}");
        assert!(
            bbox.max.z > 5.5 && bbox.max.z <= peak + 0.51,
            "bbox max z {} peak {peak}",
            bbox.max.z
        );
        assert_unit_normals(&mesh);

        assert!(Curve::nurbs_from_points(vec![], false, 8).is_err());
        assert!(Curve::nurbs_from_points(vec![Vec3::zero()], false, 0).is_err());
    }

    #[test]
    fn sweep_straight_exact_and_closed_ring() {
        let line = Curve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        let mesh = sweep_rect_along_curve(&line, 2.0, 3.0, Vec3::unit_z()).unwrap();
        assert_eq!(mesh.triangle_count(), 12);
        approx(signed_volume(&mesh), 60.0, 1e-5);
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(0.0, -1.0, -1.5), 1e-6);
        vec_approx(bbox.max, Vec3::new(10.0, 1.0, 1.5), 1e-6);

        // A zero up hint falls back to world Z (same result here).
        let defaulted = sweep_rect_along_curve(&line, 2.0, 3.0, Vec3::zero()).unwrap();
        approx(signed_volume(&defaulted), 60.0, 1e-5);

        // Closed railing ring: 32 stations, no caps, seamless wrap.
        let ring_curve = Curve::circle(Plane::xy(), 3.0, 32);
        let ring = sweep_rect_along_curve(&ring_curve, 0.4, 0.6, Vec3::unit_z()).unwrap();
        assert_eq!(ring.triangle_count(), 32 * 4 * 2);
        let volume = signed_volume(&ring);
        assert!(volume > 4.0 && volume < 5.0, "ring volume {volume}");
        let ring_bbox = ring.bounding_box();
        approx(ring_bbox.min.z, -0.3, 1e-6);
        approx(ring_bbox.max.z, 0.3, 1e-6);
        assert!(
            ring_bbox.max.x > 3.19 && ring_bbox.max.x < 3.21,
            "ring max x {}",
            ring_bbox.max.x
        );
        assert_unit_normals(&ring);

        let empty = Curve {
            points: Vec::new(),
            closed: false,
            kind: CurveKind::Polyline,
        };
        assert!(sweep_rect_along_curve(&empty, 1.0, 1.0, Vec3::unit_z()).is_err());
        assert!(sweep_rect_along_curve(&line, 0.0, 1.0, Vec3::unit_z()).is_err());
    }

    #[test]
    fn loft_sections_exact_square_frustum() {
        let bottom = Curve::rectangle(Plane::xy(), 2.0, 2.0);
        let top = Curve::rectangle(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, 3.0), Vec3::unit_z()),
            4.0,
            4.0,
        );
        // A1 = 4, A2 = 16, L = 3 -> 3/3 * (4 + 16 + 8) = 28.
        let mesh = loft_sections(&[bottom.clone(), top.clone()], true).unwrap();
        assert_eq!(mesh.triangle_count(), 16);
        approx(signed_volume(&mesh), 28.0, 1e-5);
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(-2.0, -2.0, 0.0), 1e-6);
        vec_approx(bbox.max, Vec3::new(2.0, 2.0, 3.0), 1e-6);
        assert_unit_normals(&mesh);

        let aliased = loft_curves_capped(&[bottom.clone(), top.clone()], true).unwrap();
        approx(signed_volume(&aliased), 28.0, 1e-5);

        // Three sections (2x2 -> 3x3 -> 4x4) give the same total.
        let middle = Curve::rectangle(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, 1.5), Vec3::unit_z()),
            3.0,
            3.0,
        );
        let three = loft_sections(
            &[bottom.clone(), middle, top.clone()],
            true,
        )
        .unwrap();
        assert_eq!(three.triangle_count(), 24);
        approx(signed_volume(&three), 28.0, 1e-5);

        // Uncapped loft drops the two fan caps (8 triangles).
        let open = loft_sections(&[bottom.clone(), top.clone()], false).unwrap();
        assert_eq!(open.triangle_count(), 8);

        // Differing section point counts are resampled to a common ring.
        let bottom_circle = Curve::circle(Plane::xy(), 2.0, 8);
        let top_circle = Curve::circle(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, 3.0), Vec3::unit_z()),
            1.0,
            16,
        );
        let resampled = loft_sections(&[bottom_circle, top_circle], true).unwrap();
        assert_eq!(resampled.triangle_count(), 64);
        let volume = signed_volume(&resampled);
        assert!(volume > 15.0 && volume < 25.0, "resampled loft volume {volume}");

        // Open sections loft as a sheet (single quad here).
        let sheet = loft_sections(
            &[
                Curve::line(Vec3::zero(), Vec3::unit_x()),
                Curve::line(Vec3::unit_y(), Vec3::unit_x() + Vec3::unit_y()),
            ],
            true,
        )
        .unwrap();
        assert_eq!(sheet.triangle_count(), 2);

        assert!(loft_sections(&[bottom.clone()], true).is_err());
        let open_section = Curve::line(Vec3::zero(), Vec3::unit_x());
        assert!(loft_sections(&[bottom, open_section], true).is_err());
    }
}
