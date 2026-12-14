//! ASCII DXF (R12) interchange: `3DFACE`, `LINE`, `LWPOLYLINE`,
//! `POLYLINE`/`VERTEX`/`SEQEND`, `CIRCLE`, `ARC` and layer tables.
//!
//! Meshes are exported as `3DFACE` entities on the mesh's layer and
//! imported grouped by layer (one `TriMesh` per layer, triangle soup
//! with flat normals; quad faces are triangulated). Curves are
//! exported as `LINE` (two points), `CIRCLE`/`ARC` (when the sampled
//! points lie on a fitted circle) or `POLYLINE`/`VERTEX`/`SEQEND`
//! (preserving 3D coordinates), and imported back likewise.

use std::collections::HashMap;
use std::path::Path;

use crate::curve::{Curve, CurveKind};
use crate::math::{Plane, Vec3};
use crate::mesh::TriMesh;
use crate::GeomError;

// ---------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let text = format!("{value:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn group(out: &mut String, code: i32, value: &str) {
    out.push_str(&format!("{code}\n{value}\n"));
}

fn group_f(out: &mut String, code: i32, value: f64) {
    group(out, code, &fmt_num(value));
}

/// Layer names may contain only letters, digits, `_`, `-` and `$`;
/// anything else becomes `_`. An empty layer falls back to `0`.
fn sanitize_layer(layer: &str) -> String {
    let cleaned: String = layer
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '$') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('_');
    if cleaned.is_empty() {
        "0".to_string()
    } else {
        cleaned.to_string()
    }
}

// DXF arbitrary axis algorithm: the polar cap is square, not radial.
// Both ARC angles and ARC/CIRCLE centers are expressed in this basis.
fn ocs_x(normal: Vec3) -> Vec3 {
    let [x, y, z] = tomo_dxf_arc::ocs::ocs_x([normal.x, normal.y, normal.z]);
    Vec3::new(x, y, z)
}

fn plane_from_ocs(center: Vec3, normal: Vec3) -> Plane {
    let n = normal.normalize();
    let n = if n == Vec3::zero() {
        Vec3::unit_z()
    } else {
        n
    };
    let x_axis = ocs_x(n);
    let y_axis = n.cross(x_axis);
    Plane {
        origin: x_axis * center.x + y_axis * center.y + n * center.z,
        x_axis,
        y_axis,
        normal: n,
    }
}

/// Solves a 3x3 linear system by Gaussian elimination with partial
/// pivoting; `None` when (near-)singular.
fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let mut pivot = col;
        for row in (col + 1)..3 {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        if pivot != col {
            a.swap(pivot, col);
            b.swap(pivot, col);
        }
        for row in (col + 1)..3 {
            let factor = a[row][col] / a[col][col];
            for k in col..3 {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..3).rev() {
        let mut sum = b[i];
        for k in (i + 1)..3 {
            sum -= a[i][k] * x[k];
        }
        x[i] = sum / a[i][i];
    }
    if x.iter().all(|v| v.is_finite()) {
        Some(x)
    } else {
        None
    }
}

struct CircleFit {
    center: Vec3,
    radius: f64,
    normal: Vec3,
    u_axis: Vec3,
    v_axis: Vec3,
}

/// Algebraic (Kasa) circle fit of `points` in their best plane.
/// Returns `None` for fewer than three points, degenerate planes,
/// non-finite results, or points that do not lie on a single circle
/// within a tight tolerance.
fn fit_circle(points: &[Vec3], closed: bool) -> Option<CircleFit> {
    if points.len() < 3
        || points
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
    {
        return None;
    }
    // Newell's sum requires the closing chord even for an open arc.
    // Subtract the first point so that both chord terms vanish exactly.
    let mut normal = Vec3::zero();
    for pair in points.windows(2) {
        normal = normal + (pair[0] - points[0]).cross(pair[1] - points[0]);
    }
    if normal.length() < 1e-12 {
        return None;
    }
    let normal = normal.normalize();
    if normal == Vec3::zero() {
        return None;
    }
    let u_axis = ocs_x(normal);
    let v_axis = normal.cross(u_axis);

    let centroid = points
        .iter()
        .fold(Vec3::zero(), |acc, p| acc + *p)
        .scale(1.0 / points.len() as f64);
    let pts2d: Vec<[f64; 2]> = points
        .iter()
        .map(|p| {
            let rel = *p - centroid;
            [rel.dot(u_axis), rel.dot(v_axis)]
        })
        .collect();

    // Least squares for x^2 + y^2 + D x + E y + F = 0.
    let mut ata = [[0.0f64; 3]; 3];
    let mut atb = [0.0f64; 3];
    for p in &pts2d {
        let row = [p[0], p[1], 1.0];
        let target = -(p[0] * p[0] + p[1] * p[1]);
        for i in 0..3 {
            for j in 0..3 {
                ata[i][j] += row[i] * row[j];
            }
            atb[i] += row[i] * target;
        }
    }
    let sol = solve3(ata, atb)?;
    let (d, e, f) = (sol[0], sol[1], sol[2]);
    let radius_sq = (d * d + e * e) / 4.0 - f;
    if !radius_sq.is_finite() || radius_sq <= 1e-18 {
        return None;
    }
    let radius = radius_sq.sqrt();
    let center2d = [-d / 2.0, -e / 2.0];
    let tolerance = (radius * 1e-9).clamp(1e-10, 1e-7);
    for (point, p) in points.iter().zip(&pts2d) {
        if (*point - centroid).dot(normal).abs() > tolerance {
            return None;
        }
        let dist = ((p[0] - center2d[0]).powi(2) + (p[1] - center2d[1]).powi(2)).sqrt();
        if (dist - radius).abs() > tolerance {
            return None;
        }
    }
    let center = centroid + u_axis.scale(center2d[0]) + v_axis.scale(center2d[1]);
    if !closed {
        // Require one forward sweep, including arcs crossing zero degrees.
        let mut sweep = 0.0;
        for pair in points.windows(2) {
            let a = pair[0] - center;
            let b = pair[1] - center;
            let step = a.cross(b).dot(normal).atan2(a.dot(b));
            sweep += step;
            if !step.is_finite() || step <= 0.0 || sweep >= std::f64::consts::TAU - 1e-8 {
                return None;
            }
        }
    }
    Some(CircleFit {
        center,
        radius,
        normal,
        u_axis,
        v_axis,
    })
}

fn angle_deg(fit: &CircleFit, point: Vec3) -> f64 {
    let rel = point - fit.center;
    let deg = rel.dot(fit.v_axis).atan2(rel.dot(fit.u_axis)).to_degrees();
    deg.rem_euclid(360.0)
}

// ---------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------

fn point_groups(out: &mut String, codes: [i32; 3], point: Vec3) {
    group_f(out, codes[0], point.x);
    group_f(out, codes[1], point.y);
    group_f(out, codes[2], point.z);
}

fn write_circle_entity(out: &mut String, fit: &CircleFit, is_arc: bool, start_deg: f64, end_deg: f64) {
    group(out, 0, if is_arc { "ARC" } else { "CIRCLE" });
    group(out, 8, "0");
    // Keep full precision: rounding extrusion components to six decimal
    // places can switch axes at the 1/64 boundary.
    let mut emit = |code, value: f64| group(out, code, &value.to_string());
    emit(10, fit.center.dot(fit.u_axis));
    emit(20, fit.center.dot(fit.v_axis));
    emit(30, fit.center.dot(fit.normal));
    emit(40, fit.radius);
    if is_arc {
        emit(50, start_deg);
        emit(51, end_deg);
    }
    emit(210, fit.normal.x);
    emit(220, fit.normal.y);
    emit(230, fit.normal.z);
}

fn write_polyline_entity(out: &mut String, curve: &Curve) {
    let points = &curve.points;
    group(out, 0, "POLYLINE");
    group(out, 8, "0");
    let spatial = points.iter().any(|p| p.z != 0.0);
    group(out, 66, "1");
    point_groups(out, [10, 20, 30], Vec3::zero());
    let flags = u8::from(curve.closed) | if spatial { 8 } else { 0 };
    group(out, 70, &flags.to_string());
    group_f(out, 40, 0.0);
    group_f(out, 41, 0.0);
    for point in points {
        group(out, 0, "VERTEX");
        group(out, 8, "0");
        if spatial {
            group(out, 70, "32");
        }
        for (code, value) in [(10, point.x), (20, point.y), (30, point.z)] {
            if value.is_finite() {
                group(out, code, &value.to_string());
            } else {
                group(out, code, "0");
            }
        }
    }
    group(out, 0, "SEQEND");
    group(out, 8, "0");
}

/// Builds an ASCII DXF R12 document: HEADER (`$ACADVER AC1009`),
/// a LAYER table covering `0` plus every mesh layer, a minimal
/// BLOCKS section, ENTITIES (`3DFACE` per mesh triangle, `LINE` /
/// `CIRCLE` / `ARC` / `POLYLINE` per curve) and `EOF`.
pub fn to_dxf_string(meshes: &[TriMesh], curves: &[Curve]) -> String {
    let mut out = String::new();

    // HEADER
    group(&mut out, 0, "SECTION");
    group(&mut out, 2, "HEADER");
    group(&mut out, 9, "$ACADVER");
    group(&mut out, 1, "AC1009");
    // World coordinates are metres. Strict R12 readers may ignore this newer hint.
    group(&mut out, 9, "$INSUNITS");
    group(&mut out, 70, "6");
    group(&mut out, 0, "ENDSEC");

    // TABLES: layer table (layer "0" plus every mesh layer, in order
    // of first appearance).
    let mut layers: Vec<String> = vec!["0".to_string()];
    for mesh in meshes {
        let layer = sanitize_layer(&mesh.layer);
        if !layers.contains(&layer) {
            layers.push(layer);
        }
    }
    group(&mut out, 0, "SECTION");
    group(&mut out, 2, "TABLES");
    group(&mut out, 0, "TABLE");
    group(&mut out, 2, "LAYER");
    group(&mut out, 70, &layers.len().to_string());
    let palette = [7, 1, 2, 3, 4, 5, 6];
    for (index, layer) in layers.iter().enumerate() {
        group(&mut out, 0, "LAYER");
        group(&mut out, 2, layer);
        group(&mut out, 70, "0");
        group(&mut out, 62, &palette[index % palette.len()].to_string());
        group(&mut out, 6, "CONTINUOUS");
    }
    group(&mut out, 0, "ENDTAB");
    group(&mut out, 0, "ENDSEC");

    // BLOCKS: minimal model-space block.
    group(&mut out, 0, "SECTION");
    group(&mut out, 2, "BLOCKS");
    group(&mut out, 0, "BLOCK");
    group(&mut out, 8, "0");
    group(&mut out, 2, "*Model_Space");
    group(&mut out, 70, "0");
    group_f(&mut out, 10, 0.0);
    group_f(&mut out, 20, 0.0);
    group_f(&mut out, 30, 0.0);
    group(&mut out, 3, "*Model_Space");
    group(&mut out, 0, "ENDBLK");
    group(&mut out, 8, "0");
    group(&mut out, 0, "ENDSEC");

    // ENTITIES: mesh triangles as 3DFACE.
    group(&mut out, 0, "SECTION");
    group(&mut out, 2, "ENTITIES");
    for mesh in meshes {
        let layer = sanitize_layer(&mesh.layer);
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let a = Vec3::from_f32(mesh.positions[ia]);
            let b = Vec3::from_f32(mesh.positions[ib]);
            let c = Vec3::from_f32(mesh.positions[ic]);
            group(&mut out, 0, "3DFACE");
            group(&mut out, 8, &layer);
            point_groups(&mut out, [10, 20, 30], a);
            point_groups(&mut out, [11, 21, 31], b);
            point_groups(&mut out, [12, 22, 32], c);
            // Fourth point repeats the third for a triangle.
            point_groups(&mut out, [13, 23, 33], c);
        }
    }

    // Entities: curves.
    for curve in curves {
        if curve.points.len() < 2 {
            continue;
        }
        match curve.kind {
            CurveKind::Circle => match fit_circle(&curve.points, true) {
                Some(fit) => write_circle_entity(&mut out, &fit, false, 0.0, 0.0),
                None => write_polyline_entity(&mut out, curve),
            },
            CurveKind::Arc => {
                let fitted = fit_circle(&curve.points, false);
                match fitted {
                    Some(fit) if curve.points.len() >= 3 => {
                        let start = angle_deg(&fit, curve.points[0]);
                        let end = angle_deg(&fit, *curve.points.last().unwrap());
                        write_circle_entity(&mut out, &fit, true, start, end);
                    }
                    _ => write_polyline_entity(&mut out, curve),
                }
            }
            _ if curve.kind == CurveKind::Line && curve.points.len() == 2 => {
                group(&mut out, 0, "LINE");
                group(&mut out, 8, "0");
                point_groups(&mut out, [10, 20, 30], curve.points[0]);
                point_groups(&mut out, [11, 21, 31], curve.points[1]);
            }
            _ if curve.points.len() == 2 => {
                group(&mut out, 0, "LINE");
                group(&mut out, 8, "0");
                point_groups(&mut out, [10, 20, 30], curve.points[0]);
                point_groups(&mut out, [11, 21, 31], curve.points[1]);
            }
            _ => write_polyline_entity(&mut out, curve),
        }
    }
    group(&mut out, 0, "ENDSEC");
    group(&mut out, 0, "EOF");
    out
}

/// Writes [`to_dxf_string`] to `path`.
pub fn export_dxf(meshes: &[TriMesh], curves: &[Curve], path: &Path) -> Result<(), GeomError> {
    std::fs::write(path, to_dxf_string(meshes, curves))?;
    Ok(())
}

// ---------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------

type Group = (i32, String);

fn group_value<'a>(groups: &'a [Group], code: i32) -> Option<&'a str> {
    groups
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, v)| v.as_str())
}

fn group_f64(groups: &[Group], code: i32) -> Option<f64> {
    group_value(groups, code)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn group_i64(groups: &[Group], code: i32) -> Option<i64> {
    group_value(groups, code).and_then(|v| v.trim().parse::<i64>().ok())
}

fn point_at(groups: &[Group], base: i32) -> Option<Vec3> {
    let x = group_f64(groups, base)?;
    let y = group_f64(groups, base + 10)?;
    let z = group_f64(groups, base + 20).unwrap_or(0.0);
    Some(Vec3::new(x, y, z))
}

fn entity_layer(groups: &[Group]) -> String {
    group_value(groups, 8).map_or_else(|| "0".to_string(), |v| sanitize_layer(v.trim()))
}

/// Group 42 belongs to the outgoing edge of its vertex, including the
/// closing edge only for a closed ring. Preserve nonplanar legacy chords.
fn sample_lw_bulges(
    points: Vec<Vec3>,
    closed: bool,
    bulges: &[(usize, f64)],
) -> Vec<Vec3> {
    use tomo_dxf_arc::{tessellate_bulge_segment, BULGE_SEGMENTS};
    if bulges.is_empty() || points.iter().any(|p| p.z != points[0].z) {
        return points;
    }

    let mut sampled = Vec::with_capacity(points.len());
    let mut start = 0;
    for &(i, bulge) in bulges {
        if i < start || (!closed && i + 1 == points.len()) {
            continue;
        }
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        sampled.extend_from_slice(&points[start..=i]);
        start = i + 1;
        let mut arc = tessellate_bulge_segment([a.x, a.y], [b.x, b.y], bulge, a.z, BULGE_SEGMENTS);
        arc.pop(); // Endpoints already belong to the original polyline.
        if arc.iter().flatten().all(|v| v.is_finite()) {
            sampled.extend(arc.into_iter().map(|[x, y, z]| Vec3::new(x, y, z)));
        }
    }
    sampled.extend_from_slice(&points[start..]);
    sampled
}

struct PendingPolyline {
    elevation: Option<f64>,
    closed: bool,
    points: Vec<Vec3>,
}

struct DxfImportState {
    meshes: Vec<TriMesh>,
    mesh_index_by_layer: HashMap<String, usize>,
    curves: Vec<Curve>,
    pending_polyline: Option<PendingPolyline>,
}

impl DxfImportState {
    fn new() -> Self {
        Self {
            meshes: Vec::new(),
            mesh_index_by_layer: HashMap::new(),
            curves: Vec::new(),
            pending_polyline: None,
        }
    }

    fn mesh_index_for_layer(&mut self, layer: &str) -> usize {
        if let Some(&index) = self.mesh_index_by_layer.get(layer) {
            return index;
        }
        let name = if layer == "0" { "DXF" } else { layer };
        let mut mesh = TriMesh::new(name);
        mesh.layer = layer.to_string();
        let index = self.meshes.len();
        self.meshes.push(mesh);
        self.mesh_index_by_layer.insert(layer.to_string(), index);
        index
    }

    fn finish_polyline(&mut self) {
        if let Some(pending) = self.pending_polyline.take() {
            if pending.points.len() >= 2 {
                self.curves.push(Curve::from_polyline(
                    pending.points,
                    pending.closed,
                ));
            }
        }
    }

    fn process_entity(&mut self, entity_type: &str, groups: &[Group]) -> Result<(), GeomError> {
        match entity_type {
            "3DFACE" => {
                let (Some(a), Some(b), Some(c)) =
                    (point_at(groups, 10), point_at(groups, 11), point_at(groups, 12))
                else {
                    return Ok(());
                };
                let layer = entity_layer(groups);
                let index = self.mesh_index_for_layer(&layer);
                let mesh = &mut self.meshes[index];
                mesh.add_triangle(a, b, c);
                if let Some(d) = point_at(groups, 13) {
                    if d.distance(c) > 1e-9 {
                        mesh.add_triangle(a, c, d);
                    }
                }
            }
            "LINE" => {
                if let (Some(a), Some(b)) =
                    (point_at(groups, 10), point_at(groups, 11))
                {
                    self.curves.push(Curve::line(a, b));
                }
            }
            "LWPOLYLINE" => {
                let elevation = group_f64(groups, 38).unwrap_or(0.0);
                let mut points: Vec<Vec3> = Vec::new();
                let mut bulges = Vec::new();
                let mut current: Option<Vec3> = None;
                for (code, value) in groups {
                    match *code {
                        10 => {
                            if let Some(p) = current.take() {
                                points.push(p);
                            }
                            if let Ok(x) = value.trim().parse::<f64>() {
                                if x.is_finite() {
                                    current = Some(Vec3::new(x, 0.0, elevation));
                                }
                            }
                        }
                        20 => {
                            if let (Some(p), Ok(y)) =
                                (current.as_mut(), value.trim().parse::<f64>())
                            {
                                if y.is_finite() {
                                    p.y = y;
                                }
                            }
                        }
                        30 => {
                            if let (Some(p), Ok(z)) =
                                (current.as_mut(), value.trim().parse::<f64>())
                            {
                                if z.is_finite() {
                                    p.z = z;
                                }
                            }
                        }
                        42 if current.is_some() => {
                            if let Ok(b) = value.trim().parse::<f64>() {
                                if b.is_finite() && b != 0.0 {
                                    bulges.push((points.len(), b));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(p) = current.take() {
                    points.push(p);
                }
                let closed = group_i64(groups, 70).unwrap_or(0) & 1 != 0;
                if points.len() >= 2 {
                    let plane = tomo_dxf_arc::ocs::LwPlane::parse(groups)
                        .map_err(|msg| GeomError::Parse(msg.into()))?;
                    let mut points = sample_lw_bulges(points, closed, &bulges);
                    if let Some(plane) = plane {
                        for p in &mut points {
                            let [x, y, z] = plane.world([p.x, p.y, p.z]);
                            *p = Vec3::new(x, y, z);
                        }
                    }
                    self.curves
                        .push(Curve::from_polyline(points, closed));
                }
            }
            "CIRCLE" => {
                let center = point_at(groups, 10).unwrap_or(Vec3::zero());
                let radius = group_f64(groups, 40).unwrap_or(0.0);
                if radius <= 0.0 {
                    return Ok(());
                }
                let normal = Vec3::new(
                    group_f64(groups, 210).unwrap_or(0.0),
                    group_f64(groups, 220).unwrap_or(0.0),
                    group_f64(groups, 230).unwrap_or(1.0),
                );
                let plane = plane_from_ocs(center, normal);
                self.curves.push(Curve::circle(plane, radius, 64));
            }
            "ARC" => {
                let center = point_at(groups, 10).unwrap_or(Vec3::zero());
                let radius = group_f64(groups, 40).unwrap_or(0.0);
                if radius <= 0.0 {
                    return Ok(());
                }
                let normal = Vec3::new(
                    group_f64(groups, 210).unwrap_or(0.0),
                    group_f64(groups, 220).unwrap_or(0.0),
                    group_f64(groups, 230).unwrap_or(1.0),
                );
                let start = group_f64(groups, 50).unwrap_or(0.0);
                let mut end = group_f64(groups, 51).unwrap_or(0.0);
                // DXF arcs run counter-clockwise about the normal.
                let mut sweep = end - start;
                while sweep <= 0.0 {
                    sweep += 360.0;
                }
                while sweep > 360.0 {
                    sweep -= 360.0;
                }
                if sweep <= 0.0 {
                    sweep = 360.0;
                }
                end = start + sweep;
                let segments = (((sweep / 5.0).ceil() as usize).clamp(2, 72)).max(2);
                let plane = plane_from_ocs(center, normal);
                self.curves
                    .push(Curve::arc(plane, radius, start, end, segments));
            }
            _ => {}
        }
        Ok(())
    }

    /// Handles a flushed raw entity; `VERTEX`/`SEQEND` drive the
    /// pending `POLYLINE`, other types are processed immediately
    /// (only inside ENTITIES, or when no section is tracked).
    fn flush(
        &mut self,
        entity_type: &str,
        groups: &[Group],
        in_entities: bool,
    ) -> Result<(), GeomError> {
        match entity_type {
            "POLYLINE" => {
                self.finish_polyline();
                let flags = group_i64(groups, 70).unwrap_or(0);
                // Horizontal 2D POLYLINE stores its elevation in the header.
                // Retain vertex Z for 3D, mesh and legacy vertex-only sources.
                let horizontal = group_f64(groups, 210).unwrap_or(0.0) == 0.0
                    && group_f64(groups, 220).unwrap_or(0.0) == 0.0
                    && group_f64(groups, 230).unwrap_or(1.0) > 0.0;
                let elevation = group_f64(groups, 30)
                    .filter(|z| *z != 0.0 && horizontal && flags & (8 | 16 | 64) == 0);
                self.pending_polyline = Some(PendingPolyline {
                    elevation,
                    closed: flags & 1 != 0,
                    points: Vec::new(),
                });
            }
            "VERTEX" => {
                if let Some(pending) = self.pending_polyline.as_mut() {
                    if let Some(mut p) = point_at(groups, 10) {
                        if let Some(z) = pending.elevation {
                            p.z = z;
                        }
                        pending.points.push(p);
                    }
                }
            }
            "SEQEND" => self.finish_polyline(),
            _ => {
                if in_entities {
                    self.process_entity(entity_type, groups)?;
                }
            }
        }
        Ok(())
    }
}

// Match tomo-cad's CadUnits without pulling another crate into geometry.
fn dxf_unit_scale(value: &str) -> f64 {
    match value.trim().parse::<i32>() {
        Ok(1) => 0.0254,
        Ok(2) => 0.3048,
        Ok(3) => 1609.344,
        Ok(4) => 0.001,
        Ok(5) => 0.01,
        Ok(7) => 1000.0,
        _ => 1.0, // metres, unitless, unsupported or malformed
    }
}

/// Declared $INSUNITS codes 1–7 are normalized to metres. Missing or
/// unsupported units retain raw values.
/// Imports an ASCII DXF file: `3DFACE` entities grouped by layer into
/// meshes (flat normals recomputed), `LINE`, `LWPOLYLINE`,
/// `POLYLINE`/`VERTEX`/`SEQEND`, `CIRCLE` (64-gon) and `ARC` (at most
/// 5 degrees per segment) curves. Unknown entities and tables are
/// ignored.
pub fn import_dxf(path: &Path) -> Result<(Vec<TriMesh>, Vec<Curve>), GeomError> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();

    // DXF is a sequence of group-code / value line pairs.
    let mut pairs: Vec<Group> = Vec::new();
    let mut i = 0usize;
    while i + 1 < lines.len() {
        let code_text = lines[i].trim();
        let code = code_text.parse::<i32>().map_err(|_| {
            GeomError::Parse(format!("DXF group code expected, got {code_text:?}"))
        })?;
        pairs.push((code, lines[i + 1].to_string()));
        i += 2;
    }

    let mut state = DxfImportState::new();
    let mut section: Option<String> = None;
    let mut awaiting_section_name = false;
    let mut awaiting_units = false;
    let mut scale = 1.0;
    let mut current_type: Option<String> = None;
    let mut current_section: Option<String> = None;
    let mut current_groups: Vec<Group> = Vec::new();

    for (code, value) in pairs {
        if awaiting_units && code == 70 {
            scale = dxf_unit_scale(&value);
        }
        awaiting_units =
            section.as_deref() == Some("HEADER") && code == 9 && value.trim() == "$INSUNITS";
        if code == 0 {
            if let Some(entity_type) = current_type.take() {
                let in_entities = match current_section.as_deref() {
                    Some(name) => name == "ENTITIES",
                    None => true,
                };
                let groups = std::mem::take(&mut current_groups);
                state.flush(&entity_type, &groups, in_entities)?;
            }
            match value.as_str() {
                "SECTION" => {
                    awaiting_section_name = true;
                    section = None;
                }
                "ENDSEC" => {
                    section = None;
                    awaiting_section_name = false;
                }
                "EOF" => break,
                _ => {
                    current_type = Some(value.clone());
                    current_section = section.clone();
                    awaiting_section_name = false;
                }
            }
        } else if awaiting_section_name && code == 2 {
            section = Some(value.trim().to_string());
            awaiting_section_name = false;
        } else if current_type.is_some() {
            current_groups.push((code, value));
        }
    }
    if let Some(entity_type) = current_type.take() {
        let in_entities = match current_section.as_deref() {
            Some(name) => name == "ENTITIES",
            None => true,
        };
        let groups = std::mem::take(&mut current_groups);
        state.flush(&entity_type, &groups, in_entities)?;
    }
    state.finish_polyline();

    // Every curve, including circles and arcs, is sampled by this point.
    // Apply the same scale once to the finished curves and face vertices.
    if scale != 1.0 {
        for point in state.curves.iter_mut().flat_map(|c| &mut c.points) {
            *point = *point * scale;
        }
        for point in state.meshes.iter_mut().flat_map(|m| &mut m.positions) {
            for coordinate in point {
                *coordinate = (*coordinate as f64 * scale) as f32;
            }
        }
    }

    for mesh in &mut state.meshes {
        if !mesh.positions.is_empty() {
            mesh.compute_flat_normals();
        }
    }
    Ok((state.meshes, state.curves))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Plane, Vec3};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_dxf_{}_{}_{}.dxf",
            std::process::id(),
            stem,
            n
        ))
    }

    #[test]
    fn dxf_round_trip_box_line_circle_arc() {
        let mut mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        mesh.layer = "Steel".to_string();
        let meshes = vec![mesh];
        let curves = vec![
            Curve::line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0)),
            Curve::circle(Plane::xy(), 2.0, 8),
            Curve::arc(Plane::xy(), 3.0, 0.0, 180.0, 4),
        ];
        let path = temp_path("roundtrip");
        export_dxf(&meshes, &curves, &path).unwrap();
        let (imported_meshes, imported_curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(imported_meshes.len(), 1);
        assert_eq!(imported_meshes[0].triangle_count(), 12);
        assert_eq!(imported_meshes[0].layer, "Steel");
        let bbox = imported_meshes[0].bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6);
        assert!((bbox.max.z - 2.0).abs() < 1e-6);
        assert_eq!(imported_meshes[0].normals.len(), imported_meshes[0].positions.len());

        assert_eq!(imported_curves.len(), 3);
        assert_eq!(imported_curves[0].kind, CurveKind::Line);
        assert_eq!(imported_curves[0].points.len(), 2);
        let circle = &imported_curves[1];
        assert!(circle.closed);
        let cb = circle.bounding_box();
        assert!((cb.max.x - 2.0).abs() < 1e-6, "circle bbox max.x {}", cb.max.x);
        assert!((cb.min.y + 2.0).abs() < 1e-6);
        assert!(circle.length() > 12.0 && circle.length() < 12.6, "{}", circle.length());
        let arc = &imported_curves[2];
        assert_eq!(arc.kind, CurveKind::Arc);
        assert!((arc.points[0].x - 3.0).abs() < 1e-6);
        assert!((arc.points[0].y).abs() < 1e-6);
        let last = *arc.points.last().unwrap();
        assert!((last.x + 3.0).abs() < 1e-6, "arc end {last:?}");
        assert!(arc.length() > 9.0 && arc.length() < 9.5, "{}", arc.length());
    }

    #[test]
    fn arc_and_circle_ocs_centers_are_not_world_coordinates() {
        let center = Vec3::new(3.0, 1.5, 0.45);
        let down = plane_from_ocs(center, Vec3::new(0.0, 0.0, -1.0));
        assert_eq!(down.origin, Vec3::new(-3.0, 1.5, -0.45));
        assert_eq!(down.x_axis, Vec3::new(-1.0, 0.0, 0.0));
        let front = plane_from_ocs(center, Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(front.origin, Vec3::new(3.0, -0.45, 1.5));
        assert_eq!(front.y_axis, Vec3::unit_z());
        // At the exact boundary the nonpolar branch is required.
        let x = 1.0 / 64.0;
        let axis = ocs_x(Vec3::new(x, 0.0, (1.0_f64 - x * x).sqrt()));
        assert_eq!(axis, Vec3::unit_y());
    }

    #[test]
    fn translated_arc_preserves_grade_and_rejects_inexact_samples() {
        let center = Vec3::new(3.0, 1.5, 0.45);
        let mut plane = Plane::xy();
        plane.origin = center;
        let arc = Curve::arc(plane, 0.3, 0.0, 90.0, 18);
        let mut nonplanar = arc.clone();
        nonplanar.points[4].z += 0.00001;
        let mut distorted = arc.clone();
        distorted.points[6].x += 0.00001;
        let mut reordered = arc.clone();
        reordered.points.swap(3, 4);
        let path = temp_path("translated_arc");
        let mut reversed = arc.clone();
        reversed.points.reverse();
        let mut tilted = arc.clone();
        for p in &mut tilted.points {
            std::mem::swap(&mut p.y, &mut p.z);
        }
        let input = [arc, reversed, tilted, nonplanar, distorted, reordered];
        export_dxf(&[], &input, &path).unwrap();
        let (_, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(curves.len(), input.len());
        let out = &curves[0];
        assert_eq!(out.kind, CurveKind::Arc);
        assert!(out.points[0].distance(input[0].points[0]) < 1e-8);
        assert!(out.points.last().unwrap().distance(input[0].points[18]) < 1e-8);
        for p in &out.points {
            assert!((p.z - center.z).abs() < 1e-8);
            assert!((p.distance(center) - 0.3).abs() < 1e-8);
        }
        for (original, saved) in input[1..3].iter().zip(&curves[1..3]) {
            assert_eq!(saved.kind, CurveKind::Arc);
            assert!(saved.points[0].distance(original.points[0]) < 1e-8);
            assert!(saved.points.last().unwrap().distance(original.points[18]) < 1e-8);
        }
        for (original, saved) in input[3..].iter().zip(&curves[3..]) {
            assert_eq!(saved.kind, CurveKind::Polyline);
            assert_eq!(saved.points.len(), original.points.len());
            for (a, b) in saved.points.iter().zip(&original.points) {
                assert!(a.distance(*b) < 1e-6);
            }
        }
    }

    #[test]
    fn polyline_world_vertices_and_closure_bits() {
        for (z, closed, flags) in [(0.0, false, 0), (0.0, true, 1), (2.0, false, 8), (-2.0, true, 9)] {
            let pts = vec![
                Vec3::zero(),
                Vec3::new(1.123456789, 0.0, z),
                Vec3::new(1.0, 2.0, 0.0),
            ];
            let text = to_dxf_string(&[], &[Curve::from_polyline(pts, closed)]);
            assert!(text.contains("$INSUNITS\n70\n6\n"));
            let body = text.split_once("0\nPOLYLINE\n").unwrap().1;
            let header = body.split_once("0\nVERTEX\n").unwrap().0;
            assert!(header.contains(&format!("\n70\n{flags}\n")));
            assert_eq!(body.matches("\n70\n32\n").count(), if z == 0.0 { 0 } else { 3 });
            assert!(body.contains("\n10\n1.123456789\n"));
        }
    }

    #[test]
    fn dxf_string_structure_layers_and_entities() {
        let mut mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        mesh.layer = "Brushed Steel".to_string();
        let curves = vec![
            Curve::line(Vec3::zero(), Vec3::unit_x()),
            Curve::from_polyline(
                vec![Vec3::zero(), Vec3::new(1.0, 0.0, 5.0), Vec3::new(1.0, 1.0, 5.0)],
                false,
            ),
        ];
        let text = to_dxf_string(&[mesh], &curves);
        for needle in [
            "SECTION", "HEADER", "$ACADVER", "AC1009", "TABLES", "LAYER",
            "Brushed_Steel", "BLOCKS", "*Model_Space", "ENTITIES", "3DFACE",
            "LINE", "POLYLINE", "VERTEX", "SEQEND", "EOF",
        ] {
            assert!(text.contains(needle), "missing {needle} in:\n{text}");
        }
        // 12 box triangles -> 12 3DFACE entities.
        assert_eq!(text.matches("\n3DFACE\n").count(), 12);
    }

    #[test]
    fn shared_signed_landing_bulges() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tomo-cad/tests/fixtures/landing.dxf");
        let (meshes, curves) = import_dxf(&path).unwrap();
        assert!(meshes.is_empty());
        assert_eq!(curves.len(), 6);
        for (i, b) in [0.5, -0.5, 1.0, -1.0, 2.0, -2.0].into_iter().enumerate() {
            let curve = &curves[i];
            let y = 10.0 * i as f64;
            assert!(!curve.closed);
            assert_eq!(curve.kind, CurveKind::Polyline);
            assert_eq!(curve.points.len(), 17);
            assert_eq!(curve.points[0], Vec3::new(0.0, y, 0.45));
            assert_eq!(curve.points[16], Vec3::new(4.0, y, 0.45));
            assert!((curve.points[8].x - 2.0).abs() < 1e-10);
            assert!((curve.points[8].y - (y - 2.0 * b)).abs() < 1e-10);
            assert!(curve.points.iter().all(|p| p.z == 0.45));
        }
    }

    #[test]
    fn shared_elevated_lwpolyline_ocs() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tomo-cad/tests/fixtures/lw-ocs.dxf");
        let (_, curves) = import_dxf(&path).unwrap();
        assert_eq!(curves.len(), 3);
        assert!(curves.iter().all(|c| c.points.len() == 34));
        for ((p, q), r) in curves[0].points.iter()
            .zip(&curves[1].points)
            .zip(&curves[2].points)
        {
            assert_eq!(p.z, 0.5);
            assert_eq!(*q, Vec3::new(-p.x, p.y, -0.5));
            let tilted = Vec3::new(-p.x, 0.3 - 0.8 * p.y, 0.4 + 0.6 * p.y);
            assert!(r.distance(tilted) < 1e-10);
        }
    }

    #[test]
    fn sparse_closing_bulge_is_not_shifted_or_duplicated() {
        let path = temp_path("closing_bulge");
        let mut dxf = String::from("0\nSECTION\n2\nENTITIES\n");
        for (closed, extra) in [(1, ""), (0, ""), (1, "230\n-1\n")] {
            dxf.push_str(&format!(
                "0\nLWPOLYLINE\n90\n3\n70\n{closed}\n38\n-1\n10\n0\n20\n0\n\
                 10\n4\n20\n0\n42\n0\n10\n4\n20\n4\n42\n1\n{extra}"
            ));
        }
        dxf.push_str("0\nENDSEC\n0\nEOF\n");
        std::fs::write(&path, dxf).unwrap();
        let (_, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(curves.len(), 3);
        let ring = &curves[0];
        assert!(ring.closed);
        assert_eq!(ring.points.len(), 18);
        assert_eq!(ring.points[1], Vec3::new(4.0, 0.0, -1.0));
        assert!(ring.points[10].x.abs() < 1e-10);
        assert!((ring.points[10].y - 4.0).abs() < 1e-10);
        assert_ne!(ring.points.first(), ring.points.last());
        assert_eq!(curves[1].points.len(), 3); // open: no final segment
        assert_eq!(curves[2].points.len(), 18);
        for (p, q) in ring.points.iter().zip(&curves[2].points) {
            assert_eq!(*q, Vec3::new(-p.x, p.y, -p.z)); // -Z basis
        }
    }

    #[test]
    fn consecutive_bulges_share_one_vertex_and_keep_nonplanar_chords() {
        let path = temp_path("consecutive_bulges");
        let mut dxf = String::from("0\nSECTION\n2\nENTITIES\n");
        for z in [0, 3] {
            dxf.push_str(&format!(
                "0\nLWPOLYLINE\n90\n3\n70\n0\n10\n0\n20\n0\n42\n1\n\
                 10\n4\n20\n0\n42\n-1\n10\n8\n20\n0\n30\n{z}\n"
            ));
        }
        dxf.push_str("0\nENDSEC\n0\nEOF\n");
        std::fs::write(&path, dxf).unwrap();
        let (_, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let points = &curves[0].points;
        assert_eq!(points.len(), 33);
        assert!((points[8].y + 2.0).abs() < 1e-10);
        assert_eq!(points[16], Vec3::new(4.0, 0.0, 0.0));
        assert!((points[24].y - 2.0).abs() < 1e-10);
        assert_eq!(curves[1].points.len(), 3);
        assert_eq!(curves[1].points[2].z, 3.0);
    }

    #[test]
    fn dxf_import_polyline_landing_elevations() {
        let mut s = String::from("0\nSECTION\n2\nENTITIES\n");
        for (flags, level, end_z) in [(1, 2000, 0), (1, -450, 0), (9, 0, 350), (1, 0, 900)] {
            s.push_str(&format!("0\nPOLYLINE\n66\n1\n70\n{flags}\n10\n0\n20\n0\n30\n{level}\n"));
            for (x, y, z) in [(0, 0, 0), (9000, 0, end_z), (9000, 300, end_z), (0, 300, 0)] {
                s.push_str(&format!("0\nVERTEX\n10\n{x}\n20\n{y}\n30\n{z}\n"));
            }
            s.push_str("0\nSEQEND\n");
        }
        s.push_str("0\nENDSEC\n0\nEOF\n");
        let path = temp_path("landing");
        std::fs::write(&path, s).unwrap();
        let (_, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(curves.len(), 4);
        for (curve, level) in curves[..2].iter().zip([2000.0, -450.0]) {
            assert!(curve.closed && curve.points.len() == 4);
            assert!(curve.points.iter().all(|p| p.z == level));
        }
        assert_eq!(curves[2].points[1].z, 350.0);
        assert_eq!(curves[3].points[1].z, 900.0);
    }

    #[test]
    fn dxf_import_declared_units_scale_lines_and_faces_once() {
        let path = temp_path("insunits");
        for (code, expected) in [(4, 6.0), (5, 60.0), (6, 6000.0), (0, 6000.0), (999, 6000.0)] {
            let s = format!(
                "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{code}\n0\nENDSEC\n\
                 0\nSECTION\n2\nENTITIES\n\
                 0\nLINE\n10\n0\n20\n0\n30\n450\n11\n6000\n21\n0\n31\n450\n\
                 0\n3DFACE\n10\n0\n20\n0\n30\n450\n11\n6000\n21\n0\n31\n450\n\
                 12\n6000\n22\n3000\n32\n450\n13\n6000\n23\n3000\n33\n450\n0\nENDSEC\n0\nEOF\n"
            );
            std::fs::write(&path, s).unwrap();
            let (meshes, curves) = import_dxf(&path).unwrap();
            assert_eq!(curves[0].points[1].x, expected);
            assert!((curves[0].points[1].z - expected * 0.075).abs() < 1e-9);
            assert_eq!(meshes[0].positions[2][1], (expected / 2.0) as f32);
            assert_eq!(meshes[0].positions[2][2], (expected * 0.075) as f32);
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dxf_import_lwpolyline_polyline_circle_arc() {
        // Closed LWPOLYLINE square, 3D POLYLINE with varying Z,
        // a CIRCLE and an ARC in the XY plane.
        let mut s = String::new();
        let mut g = |code: i32, value: &str| s.push_str(&format!("{code}\n{value}\n"));
        g(0, "SECTION");
        g(2, "ENTITIES");
        // LWPOLYLINE
        g(0, "LWPOLYLINE");
        g(8, "Outlines");
        g(90, "4");
        g(70, "1");
        for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)] {
            g(10, &x.to_string());
            g(20, &y.to_string());
        }
        // POLYLINE / VERTEX / SEQEND with varying Z
        g(0, "POLYLINE");
        g(8, "0");
        g(70, "0");
        for p in [Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 7.0), Vec3::new(1.0, 1.0, 9.0)] {
            g(0, "VERTEX");
            g(10, &p.x.to_string());
            g(20, &p.y.to_string());
            g(30, &p.z.to_string());
        }
        g(0, "SEQEND");
        // CIRCLE center (10, 0) r=5
        g(0, "CIRCLE");
        g(10, "10");
        g(20, "0");
        g(30, "0");
        g(40, "5");
        // ARC center origin r=2, 0..90 degrees
        g(0, "ARC");
        g(10, "0");
        g(20, "0");
        g(30, "0");
        g(40, "2");
        g(50, "0");
        g(51, "90");
        g(0, "ENDSEC");
        g(0, "EOF");

        assert!(s.contains("LWPOLYLINE"));
        let path = temp_path("handmade");
        std::fs::write(&path, &s).unwrap();
        let (meshes, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(meshes.is_empty());
        assert_eq!(curves.len(), 4);
        assert!(curves[0].closed);
        assert_eq!(curves[0].points.len(), 4);
        assert!((curves[0].points[2].x - 4.0).abs() < 1e-9);
        assert!((curves[0].points[2].y - 3.0).abs() < 1e-9);
        assert!(!curves[1].closed);
        assert_eq!(curves[1].points.len(), 3);
        assert!((curves[1].points[1].z - 7.0).abs() < 1e-9, "{:?}", curves[1].points);
        assert!((curves[1].points[2].z - 9.0).abs() < 1e-9);
        assert!(curves[2].closed);
        let cb = curves[2].bounding_box();
        assert!((cb.min.x - 5.0).abs() < 1e-6, "{}", cb.min.x);
        assert!((cb.max.x - 15.0).abs() < 1e-6);
        let arc_last = *curves[3].points.last().unwrap();
        assert!(arc_last.x.abs() < 1e-6 && (arc_last.y - 2.0).abs() < 1e-6, "{arc_last:?}");
    }

    #[test]
    fn dxf_import_quad_3dface_triangulates() {
        let text = "\
0\nSECTION\n2\nENTITIES\n\
0\n3DFACE\n8\nSteel\n\
10\n0\n20\n0\n30\n0\n\
11\n2\n21\n0\n31\n0\n\
12\n2\n22\n2\n32\n0\n\
13\n0\n23\n2\n33\n0\n\
0\nENDSEC\n0\nEOF\n";
        let path = temp_path("quad");
        std::fs::write(&path, text).unwrap();
        let (meshes, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].layer, "Steel");
        assert_eq!(meshes[0].triangle_count(), 2);
        assert!(curves.is_empty());
        for n in &meshes[0].normals {
            assert!((Vec3::from_f32(*n).length() - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn dxf_empty_round_trip() {
        let text = to_dxf_string(&[], &[]);
        assert!(text.contains("EOF"));
        let path = temp_path("empty");
        std::fs::write(&path, text).unwrap();
        let (meshes, curves) = import_dxf(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(meshes.is_empty());
        assert!(curves.is_empty());
    }
}
