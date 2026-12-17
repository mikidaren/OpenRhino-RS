//! Body-local display derivation, separate from exact topology and measures.
use super::{
    measure::{natural, unsupported, Natural},
    *,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, TriMesh, Vec3};

const MAX_SEGMENTS: usize = 262144;
const MAX_TRIANGLES: usize = 524288;

#[derive(Debug)]
pub struct BodyDisplay {
    pub placement: RigidPlacement,
    pub mesh: TriMesh,
    pub triangle_face_ids: Vec<FaceId>,
    /// One ID per pair of coordinates in mesh.edges.
    pub edge_segment_ids: Vec<EdgeId>,
}
fn deg(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: "tessellate",
        reason: reason.into(),
    }
}
fn check_tol(t: f64) -> Result<(), BrepV2Error> {
    if t.is_finite() && t > 0. {
        Ok(())
    } else {
        Err(BrepV2Error::InvalidParameter {
            field: "chord_tolerance",
            reason: "must be finite and positive".into(),
        })
    }
}
fn count(span: f64, max_step: f64, min: usize) -> Result<usize, BrepV2Error> {
    let n = (span / max_step).ceil();
    if !n.is_finite() || n > MAX_SEGMENTS as f64 {
        return Err(deg("required subdivision exceeds display budget"));
    }
    Ok((n as usize).max(min))
}
fn packed(p: Vec3, t: f64) -> Result<[f32; 3], BrepV2Error> {
    let q = p.to_f32();
    let d = Vec3::from_f32(q).distance(p);
    if d.is_finite() && d <= t * 0.25 {
        Ok(q)
    } else {
        Err(deg("f32 display rounding exceeds chord tolerance budget"))
    }
}

/// Polyline of one exact edge in its increasing trim domain. For ellipse or
/// circle, the second derivative has norm at most max(axis radii); linear
/// interpolation error is therefore at most max_radius * step² / 8.
pub fn tessellate_edge(edge: &Edge, chord_tolerance: f64) -> Result<Vec<Vec3>, BrepV2Error> {
    check_tol(chord_tolerance)?;
    let ParameterRange { min, max } = edge.domain;
    let span = max - min;
    if !min.is_finite() || !max.is_finite() || !span.is_finite() || span <= 0. {
        return Err(deg("invalid edge parameter interval"));
    }
    let sample_ellipse = |frame: Plane, a: f64, b: f64| -> Result<Vec<Vec3>, BrepV2Error> {
        RigidPlacement::try_from(frame)?;
        if !a.is_finite() || !b.is_finite() || a <= 0. || b <= 0. || span > TAU {
            return Err(deg("invalid radii or angular span"));
        }
        let n = count(
            span,
            (4. * (chord_tolerance / a.max(b))).sqrt().min(FRAC_PI_2),
            1,
        )?;
        (0..=n)
            .map(|i| {
                let t = if i == n {
                    max
                } else {
                    min + span * (i as f64 / n as f64)
                };
                let (s, c) = t.sin_cos();
                let p = frame.point_at(a * c, b * s);
                packed(p, chord_tolerance)?;
                Ok(p)
            })
            .collect()
    };
    match &edge.curve {
        Curve3D::Line { start, end } => {
            let a = start.lerp(*end, min);
            let b = start.lerp(*end, max);
            packed(a, chord_tolerance)?;
            packed(b, chord_tolerance)?;
            if a == b {
                return Err(deg("zero-length trimmed line"));
            }
            Ok(vec![a, b])
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            if !angles.min.is_finite()
                || !angles.max.is_finite()
                || min < angles.min
                || max > angles.max
            {
                return Err(deg("arc trim outside supporting interval"));
            }
            sample_ellipse(*frame, *radius, *radius)
        }
        Curve3D::Circle { frame, radius } => sample_ellipse(*frame, *radius, *radius),
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => sample_ellipse(*frame, *radius_x, *radius_y),
        Curve3D::NurbsCurve { curve } => nurbs_wire(curve, min, max, chord_tolerance),
    }
}

/// TriMesh::new mints a random UUID. A derived view must not mint geometry
/// identity or require browser entropy in the deterministic WASM path.
fn display_mesh(id: &BodyId) -> TriMesh {
    TriMesh {
        id: format!("{}:display", id.0),
        name: "B-Rep display".into(),
        layer: "Default".into(),
        color: [192; 3],
        opacity: 1.,
        roughness: 0.6,
        metalness: 0.,
        positions: vec![],
        normals: vec![],
        indices: vec![],
        edges: vec![],
        vertex_colors: vec![],
        heatmap_meta: None,
    }
}

pub fn tessellate(body: &BrepBodyV2, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    check_tol(tol)?;

    super::validate::validate(body, 1e-9_f64.min(tol / 64.))?;
    let (f, frame, g) = match natural(body, "tessellate") {
        Ok(n) => n,
        Err(err) if body.faces.iter().all(|f| f.outer_loop.is_none()) => return Err(err),
        Err(_) => {
            if body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            {
                return planar_display(body, tol);
            }
            let f = body
                .faces
                .iter()
                .find(|f| !matches!(f.surface, Surface3D::Plane { .. }))
                .ok_or_else(|| unsupported("tessellate", "missing solid support"))?;
            match f.surface {
                Surface3D::Sphere { frame, radius } => (f, frame, Natural::Sphere(radius)),
                Surface3D::Torus {
                    frame,
                    major_radius,
                    minor_radius,
                } => (f, frame, Natural::Torus(major_radius, minor_radius)),
                Surface3D::NurbsSurface { .. } => return planar_display(body, tol),
                Surface3D::Cylinder { frame, radius } => {
                    return axial_display(body, f, frame, radius, false, tol)
                }
                Surface3D::ExtrudedSurface { .. } => return planar_display(body, tol),
                Surface3D::Cone {
                    apex_frame,
                    semi_angle,
                } => {
                    return axial_display(
                        body,
                        f,
                        apex_frame,
                        f.domain.v.max * semi_angle.tan(),
                        true,
                        tol,
                    )
                }
                _ => {
                    return Err(unsupported(
                        "tessellate",
                        "no certified chord bound for this solid",
                    ))
                }
            }
        }
    };

    let (r, s, sphere) = match g {
        Natural::Sphere(a) => (0., a, true),
        Natural::Torus(a, b) => (a, b, false),
    };
    // Along any parameter straight line inside a triangle, ||S''|| <=
    // (sqrt(R+r)*|du| + sqrt(r)*|dv|)^2. Barycentric Taylor remainders
    // are <= half that number. Allocate < tol/2 to this interpolation,
    // reserving tol/4 for casting the knots to the f32 draw buffer.
    let nu = count(TAU, 0.5 * (tol / (r + s)).sqrt(), 4)?;
    let nv = count(
        if sphere { PI } else { TAU },
        0.5 * (tol / s).sqrt(),
        if sphere { 2 } else { 4 },
    )?;
    let nv = if sphere { nv.div_ceil(2) * 2 } else { nv };
    if nu > MAX_TRIANGLES / 2 / nv {
        return Err(deg("required surface grid exceeds display budget"));
    }
    let mut mesh = display_mesh(&body.id);
    let nsec = if sphere { nv - 1 } else { nv };
    for j in 0..nsec {
        let v = if sphere {
            -FRAC_PI_2 + PI * (j + 1) as f64 / nv as f64
        } else {
            TAU * j as f64 / nv as f64
        };
        let (sv, cv) = v.sin_cos();
        for i in 0..nu {
            let (su, cu) = (TAU * i as f64 / nu as f64).sin_cos();
            let radial = frame.x_axis * cu + frame.y_axis * su;
            let normal = radial * cv + frame.normal * sv;
            let p = frame.origin + radial * r + normal * s;
            mesh.positions.push(packed(p, tol)?);
            mesh.normals.push(normal.to_f32());
        }
    }
    let ix = |j: usize, i: usize| (j * nu + i % nu) as u32;
    for j in 0..if sphere { nsec - 1 } else { nsec } {
        let k = (j + 1) % nsec;
        for i in 0..nu {
            let (a, b, c, d) = (ix(j, i), ix(j, i + 1), ix(k, i + 1), ix(k, i));
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    if sphere {
        let bottom = mesh.positions.len() as u32;
        let top = bottom + 1;
        for sign in [-1., 1.] {
            mesh.positions
                .push(packed(frame.origin + frame.normal * (sign * s), tol)?);
            mesh.normals.push((frame.normal * sign).to_f32());
        }
        for i in 0..nu {
            mesh.indices.extend_from_slice(&[
                bottom,
                ix(0, i + 1),
                ix(0, i),
                ix(nsec - 1, i),
                ix(nsec - 1, i + 1),
                top,
            ]);
        }
    }
    let mut ids = vec![f.id.clone(); mesh.triangle_count()];
    if sphere && body.faces.len() == 2 {
        let other = body
            .faces
            .iter()
            .find(|q| q.id != f.id)
            .ok_or_else(|| deg("missing second hemisphere"))?;
        // Triangle rows cannot straddle the equator: nv is even. Assign
        // sides from the exact parameter rows, not rounded render coordinates.
        let positive_f = f.domain.v.max > 0.;
        let id = |north: bool| {
            if north == positive_f {
                f.id.clone()
            } else {
                other.id.clone()
            }
        };
        let rows = nsec.saturating_sub(1);
        for j in 0..rows {
            ids[j * nu * 2..(j + 1) * nu * 2].fill(id(j + 1 >= nv / 2));
        }
        for pair in ids[rows * nu * 2..].chunks_exact_mut(2) {
            pair[0] = id(false);
            pair[1] = id(true);
        }
    }
    finish(body, mesh, ids, tol)
}

#[cfg(test)]
#[path = "tessellate_tests.rs"]
mod tests;

/// Display any collection of exact analytic edges. Stable segment IDs follow
/// each pair of endpoints even when adjacent circles share a seam point.
pub fn tessellate_wires(
    edges: &[Edge],
    tol: f64,
) -> Result<(Vec<[f32; 3]>, Vec<EdgeId>), BrepV2Error> {
    check_tol(tol)?;
    let mut pairs = Vec::new();
    let mut ids = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for edge in edges {
        if !seen.insert(&edge.id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Edge(edge.id.clone())));
        }
        let knots = tessellate_edge(edge, tol)?;
        if ids.len() + knots.len() - 1 > MAX_SEGMENTS {
            return Err(deg("total wire segment budget exceeded"));
        }
        for w in knots.windows(2) {
            let a = packed(w[0], tol)?;
            let b = packed(w[1], tol)?;
            if a == b {
                return Err(deg("f32 projection collapsed a wire segment"));
            }
            pairs.extend([a, b]);
            ids.push(edge.id.clone());
        }
    }
    Ok((pairs, ids))
}

fn finish(
    b: &BrepBodyV2,
    mut mesh: TriMesh,
    triangle_face_ids: Vec<FaceId>,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    for q in mesh.indices.chunks_exact(3) {
        let a = Vec3::from_f32(mesh.positions[q[0] as usize]);
        let v = Vec3::from_f32(mesh.positions[q[1] as usize]) - a;
        let w = Vec3::from_f32(mesh.positions[q[2] as usize]) - a;
        let n = q
            .iter()
            .map(|&i| Vec3::from_f32(mesh.normals[i as usize]))
            .fold(Vec3::zero(), |s, t| s + t);
        if v.cross(w).dot(n) <= 0. {
            return Err(deg("f32 projection collapsed or inverted a triangle"));
        }
    }
    let (pairs, edge_segment_ids) = tessellate_wires(&b.edges, tol)?;
    mesh.edges = pairs;
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids,
        edge_segment_ids,
    })
}
fn axial_display(
    b: &BrepBodyV2,
    f: &Face,
    fr: Plane,
    r: f64,
    cone: bool,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    let n = count(TAU, (4. * tol / r).sqrt().min(FRAC_PI_2), 4)?;
    if n > MAX_TRIANGLES / 4 {
        return Err(deg("axial display budget exceeded"));
    }
    let (v0, v1) = (f.domain.v.min, f.domain.v.max);
    let p = fr.origin + fr.normal * v0;
    let q = fr.origin + fr.normal * v1;
    let dr = (0..n)
        .map(|i| {
            let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
            fr.x_axis * c + fr.y_axis * s
        })
        .collect::<Vec<_>>();
    let normal = |dir: Vec3| {
        if cone {
            (dir * (v1 - v0) - fr.normal * r).normalize()
        } else {
            dir
        }
    };
    let mut mesh = display_mesh(&b.id);
    let mut ids = vec![];
    let mut add = |verts: [Vec3; 3], norms: [Vec3; 3], face: &Face| -> Result<(), BrepV2Error> {
        let base = mesh.positions.len() as u32;
        for i in 0..3 {
            mesh.positions.push(packed(verts[i], tol)?);
            mesh.normals.push(norms[i].to_f32());
        }
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
        ids.push(face.id.clone());
        Ok(())
    };
    let caps: Vec<&Face> = b
        .faces
        .iter()
        .filter(|g| matches!(g.surface, Surface3D::Plane { .. }))
        .collect();
    let cap = |pos: Vec3| -> Result<&Face, BrepV2Error> {
        caps.iter()
            .copied()
            .min_by(|a, b| {
                let d = |f: &Face| {
                    if let Surface3D::Plane { frame } = f.surface {
                        (frame.origin - pos).dot(frame.normal).abs()
                    } else {
                        f64::INFINITY
                    }
                };
                d(a).total_cmp(&d(b))
            })
            .ok_or_else(|| deg("missing cap"))
    };
    let hi = cap(q)?;
    let lo = if cone { None } else { Some(cap(p)?) };
    for i in 0..n {
        let a = dr[i];
        let z = dr[(i + 1) % n];
        let na = normal(a);
        let nz = normal(z);
        if !cone {
            add([p + a * r, p + z * r, q + z * r], [na, nz, nz], f)?;
            add([p + a * r, q + z * r, q + a * r], [na, nz, na], f)?;
        } else {
            add(
                [p, q + z * r, q + a * r],
                [normal((a + z).normalize()), nz, na],
                f,
            )?;
        }
        add([q, q + a * r, q + z * r], [fr.normal; 3], hi)?;
        if let Some(lo) = lo {
            add([p, p + z * r, p + a * r], [-fr.normal; 3], lo)?
        }
    }
    finish(b, mesh, ids, tol)
}

fn planar_display(b: &BrepBodyV2, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    use crate::brep::{bridge_hole, ear_clip_impl, merge_hole, uv_cross};
    let mut mesh = display_mesh(&b.id);
    let mut ids = vec![];
    for f in &b.faces {
        if let Surface3D::NurbsSurface { surface } = &f.surface {
            // Curved boundaries require one shared parameter grid. A shell
            // with exact line edges (e.g. a freeform roof) does not.
            if b.faces.len() > 1
                && !super::measure::planar_tensor(surface)
                && !b
                    .edges
                    .iter()
                    .all(|e| matches!(e.curve, Curve3D::Line { .. }))
            {
                return Err(unsupported(
                    "tessellate_surface",
                    "curved multi-patch edge synchronization",
                ));
            }
            let part = spline_face(b, f, tol)?;
            if ids.len() + part.triangle_count() > MAX_TRIANGLES {
                return Err(deg("combined spline display budget exceeded"));
            }
            ids.extend(std::iter::repeat_n(f.id.clone(), part.triangle_count()));
            let off = mesh.positions.len() as u32;
            mesh.positions.extend(part.positions);
            mesh.normals.extend(part.normals);
            mesh.indices.extend(part.indices.iter().map(|i| off + i));
            continue;
        }
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            displacement,
        } = &f.surface
        {
            arc_wall(&mut mesh, &mut ids, f, *frame, *radius, *displacement, tol)?;
            continue;
        }
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported("tessellate", "unsupported extrusion side"));
        };
        let mut rings = display_rings(b, f, tol)?;
        check_drawn_region(&rings, frame, tol)?;
        if rings.is_empty() {
            return Err(deg("empty face"));
        }
        let flip = f.orientation == Orientation::Reversed;
        if flip {
            for r in &mut rings {
                r.reverse();
            }
        }
        // Quadratic clipping bounds work; no forced ear/fan on concavities.
        if rings.iter().map(Vec::len).sum::<usize>() > 4096 {
            return Err(deg("planar clipping budget exceeded"));
        }
        let mut polygon = rings[0].clone();
        let mut order: Vec<_> = rings.iter().skip(1).collect();
        let right = |r: &Vec<[f64; 2]>| r.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        order.sort_by(|a, b| right(b).total_cmp(&right(a)));
        for r in order {
            let (a, c) =
                bridge_hole(&polygon, r).ok_or_else(|| deg("no safe planar hole bridge"))?;
            merge_hole(&mut polygon, r, a, c);
        }
        let points: Vec<_> = rings.iter().flatten().copied().collect();
        let idx: Vec<_> = polygon
            .iter()
            .map(|p| {
                points
                    .iter()
                    .position(|q| q == p)
                    .ok_or_else(|| deg("bridge not on boundary"))
            })
            .collect::<Result<_, _>>()?;
        // ear_clip_impl uses dimensionless orientation epsilons. Shift and
        // scale only the predicate input, keeping authoritative UVs and
        // final coordinates unchanged (nanometre shapes are not degenerate).
        let p = polygon[0];
        let size = polygon
            .iter()
            .map(|q| (q[0] - p[0]).abs().max((q[1] - p[1]).abs()))
            .fold(0., f64::max);
        if !size.is_finite() || size <= 0. {
            return Err(deg("degenerate planar clipping scale"));
        }
        let unit: Vec<_> = polygon
            .iter()
            .map(|q| [(q[0] - p[0]) / size, (q[1] - p[1]) / size])
            .collect();
        let tris = ear_clip_impl(&unit, true);
        if tris.len() + 2 != polygon.len() || ids.len() + tris.len() > MAX_TRIANGLES {
            return Err(deg("uncertified or oversized planar triangulation"));
        }
        let mut edges = std::collections::BTreeSet::new();
        let base = mesh.positions.len() as u32;
        for p in &points {
            mesh.positions
                .push(packed(frame.point_at(p[0], p[1]), tol)?);
            mesh.normals
                .push((if flip { -frame.normal } else { frame.normal }).to_f32());
        }
        for t in tris {
            let [a, c, d] = t.map(|i| idx[i]);
            if uv_cross(points[a], points[c], points[d]) <= 0.
                || ![(a, c), (c, d), (d, a)].iter().all(|e| edges.insert(*e))
            {
                return Err(deg("overlapping or collapsed planar triangulation"));
            }
            let t = [base + a as u32, base + c as u32, base + d as u32];
            mesh.indices
                .extend_from_slice(&if flip { [t[2], t[1], t[0]] } else { t });
            ids.push(f.id.clone());
        }
        let mut offset = 0;
        for ring in &rings {
            for j in 0..ring.len() {
                if !edges.remove(&(offset + j, offset + (j + 1) % ring.len())) {
                    return Err(deg("missing directed trim in tessellation"));
                }
            }
            offset += ring.len();
        }
        if !edges.iter().all(|&(a, z)| edges.contains(&(z, a))) {
            return Err(deg("noncanceling interior planar edges"));
        }
    }
    finish(b, mesh, ids, tol)
}

/// A positive-weight rational B-spline stays in the convex hull of its
/// Euclidean controls. The radius-epsilon capsule around a chord is convex;
/// containing all span controls therefore bounds the entire span, including
/// S-shaped curves that a midpoint test misses. Extract continuity spans
/// with Boehm knots and subdivide only unresolved spans. The emitted
/// chord has the same endpoints as the continuous curve, so the projected
/// curve also covers the full chord interval (two-sided Hausdorff bound).
fn nurbs_wire(c: &crate::NurbsCurve, min: f64, max: f64, t: f64) -> Result<Vec<Vec3>, BrepV2Error> {
    if c.degree > 32 || c.control_points.len() > 16384 {
        return Err(deg("NURBS complexity exceeds subdivision budget"));
    }
    c.validate()?;
    if c.degree == 0 {
        return Err(deg("degree-zero edge is not continuous geometry"));
    }
    let (a, b) = c.domain();
    if min < a || max > b {
        return Err(deg("trim outside NURBS domain"));
    }
    if !c.knots[..=c.degree].iter().all(|x| *x == a)
        || !c.knots[c.control_points.len()..].iter().all(|x| *x == b)
    {
        return Err(unsupported(
            "tessellate_edge",
            "unclamped periodic NURBS needs certified span extraction",
        ));
    }
    let mut k = 0;
    while k < c.knots.len() {
        let start = k;
        k += 1;
        while k < c.knots.len() && c.knots[k] == c.knots[start] {
            k += 1
        }
        if k - start
            > if start == 0 || k == c.knots.len() {
                c.degree + 1
            } else {
                c.degree
            }
        {
            return Err(deg("discontinuous or oversaturated knot"));
        }
    }
    let mut norm = c.clone();
    // Positive common scaling does not change a rational curve.
    let max_w = c.control_points.iter().map(|p| p.weight).fold(0., f64::max);
    for p in &mut norm.control_points {
        p.weight /= max_w;
        if p.weight < 1e-250 {
            return Err(deg("weight dynamic range exceeds subdivision precision"));
        }
        let scale = p.pos.x.abs().max(p.pos.y.abs()).max(p.pos.z.abs());
        if scale * (256. * f64::EPSILON * (c.degree + 1) as f64) > t * 0.125 {
            return Err(deg("control scale exceeds subdivision precision"));
        }
    }
    let first = norm.subcurve(min, max)?;
    let point = first.control_points[0].pos;
    packed(point, t)?;
    let mut out = vec![point];
    let mut stack = vec![(first, 0)];
    while let Some((seg, depth)) = stack.pop() {
        let (u, v) = seg.domain();
        let cs = &seg.control_points;
        let start = cs[0].pos;
        let end = cs[cs.len() - 1].pos;
        let d = end - start;
        let l = d.length();
        if !l.is_finite() {
            return Err(deg("unrepresentable chord length"));
        }
        let flat = l > 0.
            && cs.iter().all(|p| {
                let n = d * (1. / l);
                let q = p.pos - start;
                let e = q - n * q.dot(n).clamp(0., l);
                e.length() <= t * 0.5
            });
        if flat {
            packed(end, t)?;
            if out.len() > MAX_SEGMENTS {
                return Err(deg("NURBS edge exceeds segment budget"));
            }
            out.push(end);
        } else {
            if depth >= 54 {
                return Err(deg("NURBS chord bound did not converge at this tolerance"));
            }
            // Split a middle interior knot first. This preserves sharp corners,
            // avoids unbounded left-to-right extraction of a long spline,
            // and usually reduces to individual Beziers in logarithmic depth.
            let mid = seg.knots[seg.knots.len() / 2];
            let cut = if mid > u && mid < v {
                mid
            } else {
                u + (v - u) * 0.5
            };
            if !cut.is_finite() || cut <= u || cut >= v {
                return Err(deg("NURBS parameter resolution exhausted"));
            }
            let (left, right) = seg.split(cut)?;
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }
    }
    Ok(out)
}

/// Discretize the cap's directed UV trims on the same angular policy as
/// the 3D wires and translated side walls. No interpolation across a hole.
fn display_rings(b: &BrepBodyV2, f: &Face, t: f64) -> Result<Vec<Vec<[f64; 2]>>, BrepV2Error> {
    let mut total = 0;
    super::measure::trims(b, f)?
        .into_iter()
        .map(|ring| {
            let mut uv = vec![];
            for c in ring {
                match *c {
                    PCurve2D::Line { start, .. } => {
                        uv.push(start);
                        total += 1;
                    }
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } => {
                        let span = angles.max - angles.min;
                        let n = count(span, (4. * (t / radius)).sqrt().min(FRAC_PI_2), 1)?;
                        if total + n > 4096 {
                            return Err(deg("curved cap clipping budget exceeded"));
                        }
                        for j in 0..n {
                            let i = if reversed { n - j } else { j };
                            let a = angles.min + span * i as f64 / n as f64;
                            let (s, c) = a.sin_cos();
                            uv.push([center[0] + radius * c, center[1] + radius * s]);
                        }
                        total += n;
                    }
                    _ => {
                        return Err(unsupported(
                            "tessellate",
                            "no cap certificate for freeform trims",
                        ))
                    }
                }
            }
            Ok(uv)
        })
        .collect()
}
fn check_drawn_region(rings: &[Vec<[f64; 2]>], frame: Plane, t: f64) -> Result<(), BrepV2Error> {
    use super::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};
    // Project the actual f32 buffer back into the face. This detects a
    // collapsed channel or crossing holes even if every sampled edge survives.
    let mut loops = vec![];
    for r in rings {
        let points: Vec<_> = r
            .iter()
            .map(|uv| -> Result<[f64; 2], BrepV2Error> {
                let p = Vec3::from_f32(packed(frame.point_at(uv[0], uv[1]), t)?) - frame.origin;
                Ok([p.dot(frame.x_axis), p.dot(frame.y_axis)])
            })
            .collect::<Result<_, _>>()?;
        loops.push(
            points
                .iter()
                .copied()
                .zip(points.iter().copied().cycle().skip(1))
                .take(points.len())
                .map(|(start, end)| ProfileSegment::Line { start, end })
                .collect::<Vec<_>>(),
        );
    }
    if loops.is_empty() {
        return Err(deg("missing planar region"));
    }
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: loops.remove(0),
        holes: loops,
    };
    validate_profile_rings(&profile, t.min(1e-9))
        .map_err(|_| deg("rounded cap/holes no longer form a simple region"))
}
fn arc_wall(
    mesh: &mut TriMesh,
    ids: &mut Vec<FaceId>,
    f: &Face,
    fr: Plane,
    r: f64,
    d: Vec3,
    t: f64,
) -> Result<(), BrepV2Error> {
    let (u, v) = (f.domain.u, f.domain.v);
    let n = count(u.max - u.min, (4. * (t / r)).sqrt().min(FRAC_PI_2), 1)?;
    if ids.len() + 2 * n > MAX_TRIANGLES {
        return Err(deg("swept display budget exceeded"));
    }
    let base = mesh.positions.len() as u32;
    let flip = f.orientation == Orientation::Reversed;
    for i in 0..=n {
        let a = u.min + (u.max - u.min) * i as f64 / n as f64;
        let (s, c) = a.sin_cos();
        let q = fr.point_at(r * c, r * s);
        let mut n = (fr.y_axis * c - fr.x_axis * s).cross(d).normalize();
        if flip {
            n = -n
        }
        for h in [v.min, v.max] {
            mesh.positions.push(packed(q + d * h, t)?);
            mesh.normals.push(n.to_f32());
        }
    }
    for i in 0..n {
        let a = base + 2 * i as u32;
        for [i, j, k] in [[a, a + 2, a + 3], [a, a + 3, a + 1]] {
            mesh.indices
                .extend_from_slice(&if flip { [k, j, i] } else { [i, j, k] });
            ids.push(f.id.clone());
        }
    }
    Ok(())
}

/// Homogeneous derivative control polygons. Within each knot span these
/// bound numerator/denominator derivatives since the bases are a positive
/// partition of unity. All knot spans are meshed separately; no triangle
/// bridges a knot. Work in normalized coordinates for the bounds only.
#[derive(Clone, Copy)]
struct H {
    n: Vec3,
    w: f64,
}
impl H {
    fn diff(self, prev: Self, k: f64) -> Self {
        Self {
            n: (self.n - prev.n) * k,
            w: (self.w - prev.w) * k,
        }
    }
}
struct Net {
    p: usize,
    q: usize,
    u: Vec<f64>,
    v: Vec<f64>,
    nu: usize,
    nv: usize,
    data: Vec<H>,
}
impl Net {
    fn derivative(&self, along_u: bool) -> Result<Option<Net>, BrepV2Error> {
        let (deg, ks) = if along_u {
            (self.p, &self.u)
        } else {
            (self.q, &self.v)
        };
        if deg == 0 {
            return Ok(None);
        }
        let (nu, nv) = (
            self.nu - usize::from(along_u),
            self.nv - usize::from(!along_u),
        );
        let mut data = Vec::with_capacity(nu * nv);
        for i in 0..nu {
            for j in 0..nv {
                let k = if along_u { i } else { j };
                let dz = ks[k + deg + 1] - ks[k + 1];
                // A zero-support derivative basis contributes nothing on any span.
                let h = if dz == 0. {
                    H {
                        n: Vec3::zero(),
                        w: 0.,
                    }
                } else {
                    let right = if along_u {
                        (i + 1) * self.nv + j
                    } else {
                        i * self.nv + j + 1
                    };
                    self.data[right].diff(self.data[i * self.nv + j], deg as f64 / dz)
                };
                if !h.n.length().is_finite() || !h.w.is_finite() {
                    return Err(deg_error());
                }
                data.push(h);
            }
        }
        Ok(Some(Net {
            p: self.p - usize::from(along_u),
            q: self.q - usize::from(!along_u),
            u: if along_u {
                self.u[1..self.u.len() - 1].to_vec()
            } else {
                self.u.clone()
            },
            v: if along_u {
                self.v.clone()
            } else {
                self.v[1..self.v.len() - 1].to_vec()
            },
            nu,
            nv,
            data,
        }))
    }
    fn bounds(&self) -> (f64, f64) {
        self.data.iter().fold((0., 0.), |(x, w), h| {
            (x.max(h.n.length()), w.max(h.w.abs()))
        })
    }
}
fn deg_error() -> BrepV2Error {
    deg("surface derivative enclosure exceeds f64 precision")
}
fn knot_axis(knots: &[f64], n: usize, p: usize) -> Result<Vec<f64>, BrepV2Error> {
    if p == 0
        || p >= n
        || p > 32
        || knots.len() != n + p + 1
        || !knots
            .windows(2)
            .all(|w| w[0].is_finite() && w[1].is_finite() && w[0] <= w[1])
    {
        return Err(deg("invalid NURBS knot axis"));
    }
    let a = knots[p];
    let b = knots[n];
    if a >= b
        || !(b - a).is_finite()
        || !knots[..=p].iter().all(|x| *x == a)
        || !knots[n..].iter().all(|x| *x == b)
    {
        return Err(unsupported(
            "tessellate_surface",
            "only finite clamped surface domains are certified",
        ));
    }
    let mut i = 0;
    while i < knots.len() {
        let head = i;
        i += 1;
        while i < knots.len() && knots[i] == knots[head] {
            i += 1
        }
        if i - head
            > if head == 0 || i == knots.len() {
                p + 1
            } else {
                p
            }
        {
            return Err(deg("discontinuous NURBS patch"));
        }
    }
    Ok(knots.iter().map(|v| (v - a) / (b - a)).collect())
}
fn surface_grid(knots: &[f64], p: usize, n: usize, target: f64) -> Result<Vec<f64>, BrepV2Error> {
    let mut grid = vec![knots[p]];
    for k in p..n {
        let (a, b) = (knots[k], knots[k + 1]);
        if a == b {
            continue;
        }
        let m = count(b - a, target, 1)?;
        if grid.len() + m > MAX_SEGMENTS {
            return Err(deg("surface edge subdivision budget exceeded"));
        }
        for j in 1..=m {
            grid.push(if j == m {
                b
            } else {
                a + (b - a) * j as f64 / m as f64
            });
        }
    }
    if !grid.windows(2).all(|w| w[1] > w[0]) {
        return Err(deg("collapsed surface grid"));
    }
    Ok(grid)
}

/// Derive display of a validated *full rectangular* trimmed NURBS support.
/// Solver-owned topology and the NURBS representation are never replaced.
fn spline_face(b: &BrepBodyV2, f: &Face, t: f64) -> Result<TriMesh, BrepV2Error> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("tessellate_surface", "expected NURBS support"));
    };
    let (u, v) = (
        (f.domain.u.min, f.domain.u.max),
        (f.domain.v.min, f.domain.v.max),
    );
    if u != s.domain_u() || v != s.domain_v() {
        return Err(unsupported("tessellate_surface", "partial NURBS domain"));
    }
    let rings = super::measure::trims(b, f)?;
    let [r] = &rings[..] else {
        return Err(unsupported(
            "tessellate_surface",
            "expected one rectangular patch loop",
        ));
    };
    let corners = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    let mut sides = std::collections::BTreeSet::new();
    for c in r {
        let PCurve2D::Line { start, end, .. } = c else {
            return Err(unsupported("tessellate_surface", "nonrectangular UV trim"));
        };
        let (start, end) = if f.orientation == Orientation::Forward {
            (start, end)
        } else {
            (end, start)
        };
        let side = (0..4)
            .find(|&i| corners[i] == *start && corners[(i + 1) % 4] == *end)
            .ok_or_else(|| unsupported("tessellate_surface", "incomplete UV rectangle"))?;
        if !sides.insert(side) {
            return Err(deg("duplicate UV side"));
        }
    }
    if sides.len() != 4 {
        return Err(deg("missing UV side"));
    }
    spline_grid_mesh(s, &b.id, f.orientation, t)
}
fn spline_grid_mesh(
    s: &crate::NurbsSurface,
    id: &BodyId,
    orientation: Orientation,
    t: f64,
) -> Result<TriMesh, BrepV2Error> {
    check_tol(t)?;
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.control_points.is_empty()
        || s.control_points.len() > 16384
    {
        return Err(deg("invalid or excessive spline control net"));
    }
    let u = knot_axis(&s.knots_u, s.num_u, s.degree_u)?;
    let v = knot_axis(&s.knots_v, s.num_v, s.degree_v)?;
    let wmax = s.control_points.iter().map(|c| c.weight).fold(0., f64::max);
    if !wmax.is_finite() || wmax <= 0. {
        return Err(deg("invalid spline weights"));
    }
    let origin = s.control_points[0].pos;
    let mut radius: f64 = 0.;
    let mut wmin: f64 = 1.;
    let mut data = vec![];
    let mut local = s.clone();
    local.knots_u = u.clone();
    local.knots_v = v.clone();
    for cp in &mut local.control_points {
        cp.pos = cp.pos - origin;
        cp.weight /= wmax;
        if !cp.pos.length().is_finite() || !cp.weight.is_finite() || cp.weight < 1e-250 {
            return Err(deg("ill-conditioned spline control net"));
        }
        wmin = wmin.min(cp.weight);
        radius = radius.max(cp.pos.length());
        data.push(H {
            n: cp.pos * cp.weight,
            w: cp.weight,
        });
    }
    let h = Net {
        p: s.degree_u,
        q: s.degree_v,
        u: u.clone(),
        v: v.clone(),
        nu: s.num_u,
        nv: s.num_v,
        data,
    };
    let du = h.derivative(true)?.ok_or_else(deg_error)?;
    let dv = h.derivative(false)?.ok_or_else(deg_error)?;
    let bounds = |net: Option<Net>| net.map(|n| n.bounds()).unwrap_or((0., 0.));
    let (uu, uw) = bounds(du.derivative(true)?);
    let (vv, vw) = bounds(dv.derivative(false)?);
    let (uv, ww) = bounds(du.derivative(false)?);
    let (un, wu) = du.bounds();
    let (vn, wv) = dv.bounds();
    let su = (un + radius * wu) / wmin;
    let sv = (vn + radius * wv) / wmin;
    let muu = (uu + radius * uw + 2. * su * wu) / wmin;
    let mvv = (vv + radius * vw + 2. * sv * wv) / wmin;
    let muv = (uv + radius * ww + su * wv + sv * wu) / wmin;
    if ![muu, mvv, muv].iter().all(|k| k.is_finite()) {
        return Err(deg_error());
    }
    // Taylor at the barycentric UV point cancels all linear terms.
    // 2|du dv| <= du²+dv². Allocate <=tol/2 to parametric interpolation.
    let step = |m: f64| if m == 0. { 1. } else { (0.5 * t / m).sqrt() };
    let us = surface_grid(&u, s.degree_u, s.num_u, step(muu + muv))?;
    let vs = surface_grid(&v, s.degree_v, s.num_v, step(mvv + muv))?;
    if us.len() - 1 > MAX_TRIANGLES / 2 / (vs.len() - 1) {
        return Err(deg(
            "NURBS surface requires too many triangles at tolerance",
        ));
    }
    let mut mesh = display_mesh(id);
    let flip = orientation == Orientation::Reversed;
    for &a in &us {
        for &z in &vs {
            let (p, x, y) = local.derivatives(a, z);
            let n = x.cross(y).normalize();
            if n == Vec3::zero() {
                return Err(deg(
                    "singular NURBS normal; refusing an invented fallback normal",
                ));
            }
            mesh.positions.push(packed(origin + p, t)?);
            mesh.normals.push((if flip { -n } else { n }).to_f32());
        }
    }
    for i in 0..us.len() - 1 {
        for j in 0..vs.len() - 1 {
            let a = (i * vs.len() + j) as u32;
            let c = a + vs.len() as u32;
            for [i, j, k] in [[a, c, c + 1], [a, c + 1, a + 1]] {
                mesh.indices
                    .extend_from_slice(&if flip { [k, j, i] } else { [i, j, k] })
            }
        }
    }
    Ok(mesh)
}
