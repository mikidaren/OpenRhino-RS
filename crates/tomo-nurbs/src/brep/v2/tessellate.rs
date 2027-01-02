//! Body-local display derivation, separate from exact topology and measures.
use super::{
    measure::{natural, unsupported, Natural},
    *,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, TriMesh, Vec3};

#[path = "tessellate_periodic_planar.rs"]
mod periodic_planar_display;

#[path = "display_surface_curvature.rs"]
pub mod curvature;

#[path = "tessellate_section_sweep.rs"]
mod section_sweep_display;

#[path = "tessellate_revolution.rs"]
mod revolution;

#[path = "tessellate_round_band.rs"]
mod round_band;

#[path = "tessellate_bezier_prism.rs"]
mod bezier_prism;

#[path = "tessellate_quad_boundary.rs"]
mod quad_boundary;
pub use quad_boundary::{convex_quad_display_bounds, tessellate_convex_quad_boundary};

#[path = "fillet/variable_fillet_display.rs"]
mod variable_fillet_display;

#[path = "tessellate_spherical_seam.rs"]
mod spherical_seam;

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
pub(super) fn packed(p: Vec3, t: f64) -> Result<[f32; 3], BrepV2Error> {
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

/// A standalone spline uses the entire active parameter domain, including
/// an unclamped periodic seam. Refine exterior knots on a working copy
/// before applying the same certified rational subdivision as B-Rep edges.
pub fn tessellate_standalone_nurbs(
    curve: &crate::NurbsCurve,
    chord_tolerance: f64,
) -> Result<Vec<Vec3>, BrepV2Error> {
    check_tol(chord_tolerance)?;
    curve.validate()?;
    let (a, b) = curve.domain();
    if !(b - a).is_finite() {
        return Err(deg("invalid curve parameter interval"));
    }
    if curve.knots[..=curve.degree].iter().all(|x| *x == a)
        && curve.knots[curve.control_points.len()..].iter().all(|x| *x == b)
    {
        nurbs_wire(curve, a, b, chord_tolerance)
    } else {
        let clamped = super::nurbs_endpoint_clamp::clamp_curve_ends(curve)?;
        nurbs_wire(&clamped, a, b, chord_tolerance)
    }
}

/// TriMesh::new mints a random UUID. A derived view must not mint geometry
/// identity or require browser entropy in the deterministic WASM path.
pub(super) fn display_mesh(id: &BodyId) -> TriMesh {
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

/// Conservative pre-allocation display counts of a certified rounded loft:
/// [triangles, f32 positions, authoritative wire segments]. None means a
/// different native carrier; no preview mesh or geometry is produced here.
pub fn rounded_loft_display_bounds(body:&BrepBodyV2,tol:f64)->Result<Option<[usize;3]>,BrepV2Error> {
    let band=super::rounded_corner_band::candidate(body);
    if !band && !super::rounded_rectangle_loft::candidate(body) {return Ok(None);}
    check_tol(tol)?;
    let geometry_tol=1e-9_f64.min(tol/64.);
    super::validate::validate(body,geometry_tol)?;
    let n=if band {super::rounded_corner_band::certificate(body,geometry_tol)?.display_segments(tol)?}
        else {super::rounded_rectangle_loft::certificate(body,geometry_tol)?.display_segments(tol)?};
    let (triangles,points,wires)=(32*n,32*n+18,16*n+8);
    if triangles>MAX_TRIANGLES || wires>MAX_SEGMENTS {
        return Err(deg("rounded loft display exceeds combined budget"));
    }
    Ok(Some([triangles,points,wires]))
}
#[path = "oblique_collar/display.rs"]
mod oblique_collar_display;
pub fn tessellate(body: &BrepBodyV2, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    tessellate_impl(body, tol, true)
}

/// The planar Boolean solver historically admits or rejects generated exact
/// B-Rep candidates using the original display certificate. Its candidate
/// ordering depends on those rejections. Preserve that admission behavior;
/// alternate presentation triangulation must not choose solver topology.
pub(super) fn tessellate_for_boolean_certificate(body: &BrepBodyV2, tol: f64) -> Result<(), BrepV2Error> {
    tessellate_impl(body, tol, false).map(|_| ())
}

fn tessellate_impl(body: &BrepBodyV2, tol: f64, display_recovery: bool) -> Result<BodyDisplay, BrepV2Error> {
    check_tol(tol)?;
    if super::native_subd::candidate(body) { return super::native_subd::display(body,tol); }

    let geometry_tol = 1e-9_f64.min(tol / 64.);
    if super::edit::bezier_prism_candidate(body) {
        return bezier_prism::display(body,tol,super::edit::certified_bezier_prism(body,geometry_tol)?);
    }
    if let Some(proof) = super::validate::weighted_closed_ridge_certificate(body, geometry_tol) {
        return closed_ridge_display::display_weighted(body, tol, proof?);
    }
    if let Some(proof) =
        super::validate::closed_ridge_certificate(body, geometry_tol).transpose()?
    {
        return closed_ridge_display::display(body, tol, proof);
    }
    super::validate::validate(body, geometry_tol)?;
    if super::hemisphere_shell::candidate(body) || super::hemisphere_shell::open_support(body).is_some() {
        return super::hemisphere_shell::display(body, tol);
    }
    if super::revolved_sector_solid::candidate(body) {
        return super::revolved_sector_solid::display(body, tol);
    }
    if super::ruled_tower::candidate(body) {
        let (mesh, ids) = super::ruled_tower::display(body, tol, MAX_TRIANGLES)?;
        return finish(body, mesh, ids, tol);
    }
    if super::validate::finite_open_cylinder(body) {
        let f = &body.faces[0];
        let Surface3D::Cylinder { frame, radius } = f.surface else {
            return Err(unsupported("tessellate", "missing certified open cylinder"));
        };
        // This sheet has four free edges, not two end caps. Use its actual
        // finite angular/axial trim and the original edge masters for picks.
        let mut mesh = display_mesh(&body.id);
        let mut ids = Vec::new();
        arc_wall(&mut mesh, &mut ids, f, frame, radius, frame.normal, tol)?;
        return finish(body, mesh, ids, tol);
    }
    if super::oblique_collar::candidate(body) {
        if let Ok(proof) = super::oblique_collar::certify(body,geometry_tol) {
            return oblique_collar_display::display(body,proof,tol);
        }
    }
    if super::boolean::oblique_cylinder::candidate(body) {
        if let Ok(proof) = super::boolean::oblique_cylinder::proof(body, geometry_tol) {
            return oblique_cylinder_display::display(body, proof, tol);
        }
    }
    if super::boolean::periodic_strip_cut::is_planar_product(body) {
        return periodic_planar_display::display_periodic_planar(body, geometry_tol, tol);
    }
    if super::spline_trim::candidate(body) || super::surface_trim::candidate(body) {
        return trimmed_patch_display(body, tol);
    }
    if super::circular_grid::Grid::read(body).is_some(){return planar_display(body,tol,display_recovery)}
    if super::extra_primitives::candidate(body) {
        super::extra_primitives::certificate(body)?;
        return super::extra_primitives::display(body, tol);
    }
    if super::extra_surface_ops::candidate(body) {
        return super::extra_surface_ops::display(body, tol);
    }
    if super::rounded_corner_band::candidate(body) {
        let proof=super::rounded_corner_band::certificate(body,geometry_tol)?;
        return section_sweep_display::display_corner_band(body,tol,proof.display_segments(tol)?);
    }
    if super::rounded_rectangle_loft::candidate(body) {
        let proof=super::rounded_rectangle_loft::certificate(body,geometry_tol)?;
        return section_sweep_display::display_homothetic(body,tol,proof.display_segments(tol)?);
    }
    if super::section_sweep::candidate(body) {
        let proof = super::section_sweep::certificate(body, geometry_tol)?;
        // A factored SectionSweep draws its checked Cartesian view. Charge
        // the uniform bound against the existing budget, never against the
        // model geometry or validation tolerance.
        let geometry_drift = if super::section_sweep::factored(body) {
            proof.view_error()?
        } else { 0. };
        let draw_tol = if geometry_drift == 0. { tol } else { (tol - geometry_drift).next_down() };
        check_tol(draw_tol)?;
        return section_sweep_display::display(body, draw_tol, proof.display_hessian());
    }
    if super::fillet::edge_fillet_rim::candidate(body) {
        return rim_display(body,tol,super::fillet::edge_fillet_rim::certificate(body,geometry_tol)?);
    }
    if super::validate::spherical_seam_candidate(body)
        || super::fillet::spherical_star::candidate(body)
    {
        // Both exact finite families share the same quarter-circle master
        // lattice. The display is derived only after full body validation.
        return spherical_seam::display(body, tol);
    }
    if super::boolean::height_partition::candidate(body) {
        return height_partition_display::display(body, tol);
    }
    if level_oculus_display::candidate(body) { return level_oculus_display::display(body, tol); }
    if super::validate::closed_graph_candidate(body) { return curved_graph_display::display(body,tol); }
    if let Some(display) = variable_fillet_display::display(body, tol) {
        return display;
    }
    if let Some(Ok(proof)) = super::fillet::oblique_edge_roll::proof(body, geometry_tol) {
        return variable_fillet_display::display_translated(body, &proof.wall, tol);
    }
    if round_band::candidate(body) {
        return round_band::display(body, tol);
    }
    if super::fillet::edge_chamfer::has_frustum(body) {
        let profile = super::fillet::edge_chamfer::axial_profile(body, geometry_tol)?;
        return profile_display(body, &profile, tol);
    }
    if super::sweep_extrude::wall_candidate(body) {
        let mut mesh=display_mesh(&body.id);
        let mut ids=Vec::new();
        for f in &body.faces{
            let Surface3D::NurbsSurface{surface}=&f.surface else {unreachable!()};
            let (local, origin, us, vs) = spline_grid_plan_impl(surface, tol, None, true)?;
            let wall_ends = [wall_end_limit(surface, false), wall_end_limit(surface, true)];
            let part = draw_spline_grid_with_wall_ends(&local, origin, &body.id, f.orientation, tol, &us, &vs, None, wall_ends)?;
            if ids.len()+part.triangle_count()>MAX_TRIANGLES{return Err(deg("wall display budget exceeded"));}
            ids.extend(std::iter::repeat_n(f.id.clone(),part.triangle_count()));
            let base=mesh.positions.len() as u32;
            mesh.positions.extend(part.positions);mesh.normals.extend(part.normals);
            mesh.indices.extend(part.indices.into_iter().map(|i|i+base));
        }
        return finish(body,mesh,ids,tol);
    }
    if super::validate::ruled_strip_target(body) {
        return ruled_strip_display::display(body, tol);
    }
    if let Some((skin, disk, frame, r)) = super::validate::hemisphere_support(body) {
        return hemisphere_display(body, skin, disk, frame, r, tol);
    }
    if let ([shell], [f]) = (body.shells.as_slice(), body.faces.as_slice()) {
        if shell.kind == ShellKind::Open && matches!(f.surface, Surface3D::RevolvedSurface { .. }) {
            return revolution::display(body, f, tol);
        }
    }
    let (f, frame, g) = match natural(body, "tessellate") {
        Ok(n) => n,
        Err(err) if body.faces.iter().all(|f| f.outer_loop.is_none()) => return Err(err),
        Err(_) => {
            if body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            {
                return planar_display(body, tol, display_recovery);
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
                Surface3D::NurbsSurface { .. } if is_polar_sector(body) => {
                    return polar_display_core(body, f, tol).map(|(display, _)| display)
                }
                Surface3D::NurbsSurface { .. } => return planar_display(body, tol, display_recovery),
                Surface3D::Cylinder { frame, radius } => {
                    return axial_display(body, f, frame, radius, false, tol)
                }
                Surface3D::ExtrudedSurface { .. } => return planar_display(body, tol, display_recovery),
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
    let whole_sphere = sphere
        && body.faces.iter().all(|f| f.domain.u.min == 0. && f.domain.u.max == TAU)
        && match body.faces.as_slice() {
            [face] => face.outer_loop.is_none()
                && face.domain.v.min == -FRAC_PI_2 && face.domain.v.max == FRAC_PI_2,
            [a, b] => matches!((&a.surface, &b.surface),
                (Surface3D::Sphere { frame: fa, radius: ra }, Surface3D::Sphere { frame: fb, radius: rb })
                    if fa == fb && ra == rb)
                && ((a.domain.v.min, a.domain.v.max, b.domain.v.min, b.domain.v.max)
                    == (0., FRAC_PI_2, -FRAC_PI_2, 0.)
                    || (b.domain.v.min, b.domain.v.max, a.domain.v.min, a.domain.v.max)
                    == (0., FRAC_PI_2, -FRAC_PI_2, 0.)),
            _ => false,
        };
    // For a whole sphere, ||D²S[a,b]||²/r² =
    // cos²(v)(a²+b²)² + sin²(v)(4a²b²+b⁴) <= 4(a²+b²)²/3.
    // In the barycentric Taylor remainder the linear terms cancel.
    // Parameter variance in a cell of width h is at most h²/4 on each
    // axis, so the interpolation error is <= r*h²/(2*sqrt(3)).
    // 1.3² < sqrt(3): keep the existing tol/2 interpolation allowance
    // and the unchanged tol/4 f32 packing check. Other families keep
    // their original sampling and the same overall tolerance.
    let step = |radius: f64| {
        let root = (tol / radius).sqrt();
        if whole_sphere { (1.3 * root).next_down().min(FRAC_PI_2) } else { 0.5 * root }
    };
    let nu = count(TAU, step(r + s), 4)?;
    let nv = count(
        if sphere { PI } else { TAU },
        step(s),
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

fn hemisphere_display(
    body: &BrepBodyV2,
    skin: &Face,
    disk: &Face,
    frame: Plane,
    r: f64,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    let max_step = 0.5 * (tol / r).sqrt();
    let nu = count(TAU, max_step, 4)?;
    let nv = count(FRAC_PI_2, max_step, 1)?;
    if nu > MAX_TRIANGLES / 2 / nv {
        return Err(deg("required hemisphere grid exceeds display budget"));
    }
    let mut m = display_mesh(&body.id);
    let point = |normal: Vec3| packed(frame.origin + normal * r, tol);
    for j in 0..nv {
        let (sv, cv) = (FRAC_PI_2 * j as f64 / nv as f64).sin_cos();
        for i in 0..nu {
            let (su, cu) = (TAU * i as f64 / nu as f64).sin_cos();
            let n = (frame.x_axis * cu + frame.y_axis * su) * cv + frame.normal * sv;
            m.positions.push(point(n)?);
            m.normals.push(n.to_f32());
        }
    }
    let ix = |j: usize, i: usize| (j * nu + i % nu) as u32;
    for j in 0..nv - 1 {
        for i in 0..nu {
            let (a, b, c, d) = (ix(j, i), ix(j, i + 1), ix(j + 1, i + 1), ix(j + 1, i));
            m.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    let top = m.positions.len() as u32;
    m.positions.push(point(frame.normal)?);
    m.normals.push(frame.normal.to_f32());
    for i in 0..nu {
        m.indices
            .extend_from_slice(&[ix(nv - 1, i), ix(nv - 1, i + 1), top]);
    }
    let mut ids = vec![skin.id.clone(); m.triangle_count()];
    let cap_ring = m.positions.len() as u32;
    // Same boundary positions, with independent normals for the sharp seam.
    m.positions.extend_from_within(..nu);
    m.normals
        .extend(std::iter::repeat_n((-frame.normal).to_f32(), nu));
    let center = m.positions.len() as u32;
    m.positions.push(packed(frame.origin, tol)?);
    m.normals.push((-frame.normal).to_f32());
    for i in 0..nu {
        m.indices.extend_from_slice(&[
            center,
            cap_ring + ((i + 1) % nu) as u32,
            cap_ring + i as u32,
        ]);
        ids.push(disk.id.clone());
    }
    check_draw_triangles(&m)?;
    let [edge] = body.edges.as_slice() else {
        return Err(deg("certified hemisphere has no unique equator"));
    };
    for i in 0..nu {
        let p = m.positions[i];
        let q = m.positions[(i + 1) % nu];
        if p == q {
            return Err(deg("f32 projection collapsed an equator segment"));
        }
        m.edges.extend([p, q]);
    }
    Ok(BodyDisplay {
        placement: body.placement,
        mesh: m,
        triangle_face_ids: ids,
        edge_segment_ids: vec![edge.id.clone(); nu],
    })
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

fn check_draw_triangles(mesh: &TriMesh) -> Result<(), BrepV2Error> {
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
    Ok(())
}

pub(super) fn finish(
    b: &BrepBodyV2,
    mut mesh: TriMesh,
    triangle_face_ids: Vec<FaceId>,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    check_draw_triangles(&mesh)?;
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

fn planar_display(b: &BrepBodyV2, tol: f64, display_recovery: bool) -> Result<BodyDisplay, BrepV2Error> {
    let original = planar_display_impl(b, tol, false);
    // A repeated bridge occurrence arises when a previous inner ring is
    // merged. Preserve the complete, already-certified historical display
    // (including triangle order and picks) wherever it succeeds. The retry
    // builds an independent mesh and runs the same complete certificate.
    if display_recovery && original.is_err() && b.faces.iter().any(|f| f.inner_loops.len() > 1) {
        planar_display_impl(b, tol, true).or(original)
    } else {
        original
    }
}

fn planar_display_impl(b: &BrepBodyV2, tol: f64, recover_bridge: bool) -> Result<BodyDisplay, BrepV2Error> {
    use crate::planar_display_trim::{bridge_hole, bridge_hole_for_display, ear_clip_impl, ear_clip_ranked, merge_hole, uv_cross};
    let mut mesh = display_mesh(&b.id);
    let mut ids = vec![];
    for f in &b.faces {
        let affine = super::affine_trim::open_with_hole(b, f);
        if affine.is_none() {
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
        }
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            displacement,
        } = &f.surface
        {
            if !f.inner_loops.is_empty() || super::boolean::curved_opening::seam_candidate(b) {
                for domain in super::boolean::curved_opening::display_cells(b, f)? {
                    let mut strip = f.clone();
                    strip.domain = domain;
                    arc_wall(&mut mesh, &mut ids, &strip, *frame, *radius, *displacement, tol)?;
                }
            } else {
                arc_wall(&mut mesh, &mut ids, f, *frame, *radius, *displacement, tol)?;
            }
            continue;
        }
        if let Surface3D::Cylinder{frame,radius}=f.surface{
            arc_wall(&mut mesh,&mut ids,f,frame,radius,frame.normal,tol)?;
            continue;
        }
        let mut rings = display_rings(b, f, tol)?;
        let frame = if let Some(chart) = affine {
            for p in rings.iter_mut().flatten() {
                *p = chart.local(*p);
            }
            chart.frame
        } else if let Surface3D::Plane { frame } = f.surface {
            frame
        } else {
            return Err(unsupported("tessellate", "unsupported extrusion side"));
        };
        // Bound both the linear-region certificate and quadratic clipping.
        // No forced ear/fan on concavities.
        if rings.iter().map(Vec::len).sum::<usize>() > 4096 {
            return Err(deg("planar clipping budget exceeded"));
        }
        check_drawn_region(&rings, frame, f.orientation, tol)?;
        let flip = f.orientation == Orientation::Reversed;
        if flip {
            for r in &mut rings {
                r.reverse();
            }
        }
        let mut polygon = rings[0].clone();
        let mut order: Vec<_> = rings.iter().skip(1).collect();
        let right = |r: &Vec<[f64; 2]>| r.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        order.sort_by(|a, b| right(b).total_cmp(&right(a)));
        for r in order {
            let bridge = if recover_bridge { bridge_hole_for_display(&polygon, r) } else { bridge_hole(&polygon, r) };
            let (a, c) = bridge.ok_or_else(|| deg("no safe planar hole bridge"))?;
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
        // Preserve old triangulation for every already representable face.
        // If an internal diagonal creates a nearly collinear/inverted f32
        // triangle, reselect only the display diagonals. No boundary point is
        // moved, welded or discarded, and the existing topology/edge checks
        // below still prove complete coverage of all directed trims.
        let draw_points = points
            .iter()
            .map(|p| packed(frame.point_at(p[0], p[1]), tol))
            .collect::<Result<Vec<_>, _>>()?;
        let normal = Vec3::from_f32(frame.normal.to_f32());
        let rank = |tri: [usize; 3]| -> Option<f64> {
            let [a, c, d] = tri.map(|i| idx[i]);
            if uv_cross(points[a], points[c], points[d]) <= 0. {
                return None;
            }
            let a = Vec3::from_f32(draw_points[a]);
            let c = Vec3::from_f32(draw_points[c]);
            let d = Vec3::from_f32(draw_points[d]);
            let v = c - a;
            let w = d - a;
            let area = v.cross(w).dot(normal);
            let scale = v.dot(v).max(w.dot(w)).max((d - c).dot(d - c));
            (area > 0. && scale > 0.).then_some(area / scale)
        };
        let mut tris = ear_clip_impl(&unit, true);
        if tris.len() + 2 != polygon.len() || tris.iter().any(|&t| rank(t).is_none()) {
            tris = ear_clip_ranked(&unit, &rank);
        }
        if tris.len() + 2 != polygon.len() || ids.len() + tris.len() > MAX_TRIANGLES {
            return Err(deg("uncertified or oversized planar triangulation"));
        }
        let mut edges = std::collections::BTreeSet::new();
        let base = mesh.positions.len() as u32;
        for p in draw_points {
            mesh.positions.push(p);
            mesh.normals.push((if flip { -frame.normal } else { frame.normal }).to_f32());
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

/// The exactly validated graph trim has one simple ordered loop. Use the
/// exact same adaptive 3D edge samples as the wire pass, and refuse if
/// projecting into the fill chart would alter even a packed boundary point.
fn display_planar_graph_ring(
    b: &BrepBodyV2,
    f: &Face,
    t: f64,
) -> Result<Vec<[f64; 2]>, BrepV2Error> {
    super::boolean::mixed_trim::certify_planar_graph_trim(b, 1e-9_f64.min(t / 64.))?;
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported("tessellate", "missing planar graph chart"));
    };
    let mut out = Vec::new();
    for c in face_coedges(b, f)? {
        let e = b.edges.iter().find(|e| e.id == c.edge)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(c.edge.clone())))?;
        let mut wire = tessellate_edge(e, t)?;
        if c.orientation == Orientation::Reversed {
            wire.reverse();
        }
        // The final sample belongs to the next coedge; emit it exactly once.
        wire.pop();
        if out.len() + wire.len() > 4096 {
            return Err(deg("planar graph clipping budget exceeded"));
        }
        for p in wire {
            let d = p - frame.origin;
            let uv = [d.dot(frame.x_axis), d.dot(frame.y_axis)];
            let lifted = frame.point_at(uv[0], uv[1]);
            if packed(lifted, t)? != packed(p, t)? {
                return Err(deg("planar graph fill must share packed wire points"));
            }
            out.push(uv);
        }
    }
    Ok(out)
}

/// Discretize the cap's directed UV trims on the same angular policy as
/// the 3D wires and translated side walls. No interpolation across a hole.
fn display_rings(b: &BrepBodyV2, f: &Face, t: f64) -> Result<Vec<Vec<[f64; 2]>>, BrepV2Error> {
    if super::boolean::mixed_trim::planar_graph_candidate(b) {
        return display_planar_graph_ring(b, f, t).map(|r| vec![r]);
    }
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
fn check_drawn_region(
    rings: &[Vec<[f64; 2]>],
    frame: Plane,
    orientation: Orientation,
    t: f64,
) -> Result<(), BrepV2Error> {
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
    let model_tol = t.min(1e-9);
    match validate_profile_rings(&profile, model_tol) {
        Ok(()) => return Ok(()),
        // These are already rounded line segments. Only on the analytic
        // profile's scale refusal, prove their actual region with the core
        // linear BRep predicate at the same tolerance and face sense.
        Err(BrepV2Error::UnsupportedDegeneracy { operation: "planar profile", reason })
            if reason == "model coordinates exceed requested precision" => {
            let rounded = std::iter::once(&profile.outer)
                .chain(&profile.holes)
                .map(|ring| ring.iter().map(|edge| edge.at(0.)).collect())
                .collect::<Vec<_>>();
            if super::validate::region(&rounded, orientation, model_tol).is_some() {
                return Ok(());
            }
        }
        Err(_) => {}
    }
    Err(deg("rounded cap/holes no longer form a simple region"))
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
    super::measure::full_tensor_face(b, f, s, "tessellate_surface")?;
    spline_grid_mesh(s, &b.id, f.orientation, t)
}
fn spline_grid_mesh(
    s: &crate::NurbsSurface,
    id: &BodyId,
    orientation: Orientation,
    t: f64,
) -> Result<TriMesh, BrepV2Error> {
    let (local, origin, us, vs) = spline_grid_plan(s, t)?;
    draw_spline_grid(&local, origin, id, orientation, t, &us, &vs, None)
}

// TwoSum recovers the exact residual of an IEEE binary64 addition.
fn raster_rebase(a: Vec3, b: Vec3, t: f64) -> Option<Vec3> {
    let exact_budget = t * 0.03125;
    let add = |x: f64, y: f64| {
        let sum = x + y;
        let y_part = sum - x;
        let residual = (x - (sum - y_part)) + (y - y_part);
        (sum.is_finite() && residual.is_finite() && residual.abs() <= exact_budget).then_some(sum)
    };
    // Per-axis budget bounds the whole vector by <=3t/32 (<t/8).
    Some(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}

#[cfg(test)]
#[path = "tessellate_spline_rebase_tests.rs"]
mod spline_rebase_tests;

#[cfg(test)]
mod translated_wall_grid_tests {
    use super::*;
    use crate::{ControlPoint, NurbsSurface};

    #[test]
    fn repeated_wall_end_uses_forward_limit_but_not_a_parallel_ruling() {
        let x = Vec3::unit_x();
        let y = Vec3::unit_y();
        let rail = |positions: [Vec3; 4], delta| {
            let curve = crate::NurbsCurve::new(
                3, vec![0., 0., 0., 0., 1., 1., 1., 1.],
                positions.into_iter().zip([1., 0.5, 2., 1.])
                    .map(|(p, w)| ControlPoint::new(p, w)).collect(),
                false,
            ).unwrap();
            NurbsSurface::extrude(&curve, delta)
        };
        let positions = [Vec3::zero(), Vec3::zero(), x, x];
        let regular_strip = rail(positions, y);
        for terminal in [false, true] {
            let limit = wall_end_limit(&regular_strip, terminal).unwrap();
            for v in [0., 0.5, 1.] {
                assert_eq!(limit.normal(v), Vec3::unit_z());
            }
        }
        let id = BodyId("stationary-wall-end".into());
        // At 1 mm the generic rational enclosure requests more triangles
        // than the display budget, before the normal check. Use 2 mm here:
        // the generic plan fits, but the exact endpoint derivative is
        // still zero. Compare the same chart with and without wall proof.
        let tolerance = 0.002;
        let (local, origin, us, vs) = spline_grid_plan(&regular_strip, tolerance).unwrap();
        let err = draw_spline_grid(&local, origin, &id, Orientation::Forward, tolerance, &us, &vs, None)
            .unwrap_err();
        assert!(err.to_string().contains("singular NURBS normal"), "{err}");

        let (local, origin, us, vs) =
            spline_grid_plan_impl(&regular_strip, tolerance, None, true).unwrap();
        let wall_ends = [wall_end_limit(&regular_strip, false), wall_end_limit(&regular_strip, true)];
        let mesh = draw_spline_grid_with_wall_ends(
            &local, origin, &id, Orientation::Forward, tolerance, &us, &vs, None, wall_ends,
        ).unwrap();
        assert!(mesh.triangle_count() > 0);
        assert!(mesh.normals.iter().all(|&n| {
            Vec3::from_f32(n).distance(Vec3::unit_z()) < 1e-6
        }));
        let parallel = rail(positions, x);
        let wall_ends = [wall_end_limit(&parallel, false), wall_end_limit(&parallel, true)];
        assert!(wall_ends.iter().all(Option::is_some));
        let (local, origin, us, vs) = spline_grid_plan_impl(&parallel, 0.001, None, true).unwrap();
        assert!(draw_spline_grid_with_wall_ends(&local, origin, &id, Orientation::Forward, 0.001, &us, &vs, None, wall_ends)
            .unwrap_err().to_string().contains("singular NURBS normal"));
    }

    #[test]
    fn translated_wall_requires_exact_paired_weights_and_displacements() {
        let eps = f64::EPSILON / 4.;
        let surface = |x, w| {
            let rows = [
                ControlPoint::new(Vec3::zero(), 1.),
                ControlPoint::new(Vec3::unit_x(), 1.),
                ControlPoint::new(Vec3::new(x, 1., 0.), 0.5),
                ControlPoint::new(Vec3::new(1., 1., 0.), w),
            ];
            NurbsSurface::new(
                1, 1, vec![0., 0., 1., 1.], vec![0., 0., 1., 1.], 2, 2, rows.to_vec(),
            ).unwrap()
        };
        let exact = surface(0., 0.5);
        assert!(exact_translated_rows(&exact));
        let (_, _, _, vs) = spline_grid_plan_impl(&exact, 0.001, None, true).unwrap();
        assert_eq!(vs, vec![0., 1.]);
        assert_eq!(1. - eps, 1., "the unequal exact differences round equally");
        for fallback in [surface(eps, 0.5), surface(0., 0.75)] {
            assert!(!exact_translated_rows(&fallback));
            let (_, _, expected_u, expected_v) = spline_grid_plan(&fallback, 0.001).unwrap();
            let (_, _, u, v) = spline_grid_plan_impl(&fallback, 0.001, None, true).unwrap();
            assert_eq!((u, v), (expected_u, expected_v));
        }
    }
}

fn spline_grid_plan(
    s: &crate::NurbsSurface,
    t: f64,
) -> Result<(crate::NurbsSurface, Vec3, Vec<f64>, Vec<f64>), BrepV2Error> {
    spline_grid_plan_with_hessian(s, t, None)
}

// A caller may supply a geometry-certified Hessian for this exact chart.
// Generic NURBS continue to use the original homogeneous net enclosure.
fn spline_grid_plan_with_hessian(
    s: &crate::NurbsSurface,
    t: f64,
    hessian: Option<(f64, f64, f64)>,
) -> Result<(crate::NurbsSurface, Vec3, Vec<f64>, Vec<f64>), BrepV2Error> {
    spline_grid_plan_impl(s, t, hessian, false)
}

// Work on the exact f64 controls that draw_spline_grid actually samples.
// A recovered rounded wall translation alone is insufficient: two pairs
// can round to the same difference while their exact residuals differ.
fn exact_translated_rows(s: &crate::NurbsSurface) -> bool {
    if s.degree_v != 1 || s.num_v != 2 || s.knots_v.as_slice() != [0., 0., 1., 1.] {
        return false;
    }
    let displacement = |pair: &[crate::ControlPoint]| {
        if pair[0].weight != pair[1].weight {
            return None;
        }
        let a = pair[0].pos;
        let b = pair[1].pos;
        let exact_sub = |x: f64, y: f64| {
            // Knuth TwoSum, with -y as the second summand (no magnitude
            // ordering assumption). Equal (hi, lo) proves equal x-y.
            let sum = x - y;
            let y_virtual = sum - x;
            let residual = (x - (sum - y_virtual)) + (-y - y_virtual);
            (sum.is_finite() && residual.is_finite()).then_some((sum, residual))
        };
        Some([exact_sub(b.x, a.x)?, exact_sub(b.y, a.y)?, exact_sub(b.z, a.z)?])
    };
    let mut rows = s.control_points.chunks_exact(2);
    let Some(first) = rows.next().and_then(displacement) else {
        return false;
    };
    rows.all(|pair| displacement(pair) == Some(first))
}

fn spline_grid_plan_impl(
    s: &crate::NurbsSurface,
    t: f64,
    hessian: Option<(f64, f64, f64)>,
    translated_wall: bool,
) -> Result<(crate::NurbsSurface, Vec3, Vec<f64>, Vec<f64>), BrepV2Error> {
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
        // Positive rational basis coefficients form a partition of unity:
        // perturbing each re-based control by <t/8 bounds position drift
        // at every (u,v), rather than only at the stored corner samples.
        cp.pos = raster_rebase(cp.pos, origin * -1., t)
            .ok_or_else(|| deg("spline control rebasing exceeds chord tolerance budget"))?;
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
    let (muu, mvv, muv) = if let Some(hessian) = hessian {
        hessian
    } else if translated_wall && exact_translated_rows(&local) {
        // The linear V basis and equal paired weights imply S(u,v) =
        // C(u) + v * delta. Only the rational rail has curvature. Bound it
        // with the same homogeneous derivative enclosure as the generic
        // path, but without the artificial transverse derivative terms.
        let radius = local.control_points.iter().step_by(2)
            .map(|cp| cp.pos.length()).fold(0., f64::max);
        let rail = Net {
            p: s.degree_u,
            q: 0,
            u: u.clone(),
            v: vec![0., 1.],
            nu: s.num_u,
            nv: 1,
            data: data.into_iter().step_by(2).collect(),
        };
        let du = rail.derivative(true)?.ok_or_else(deg_error)?;
        let (un, wu) = du.bounds();
        let (uu, uw) = du.derivative(true)?.map_or((0., 0.), |d| d.bounds());
        let su = (un + radius * wu) / wmin;
        ((uu + radius * uw + 2. * su * wu) / wmin, 0., 0.)
    } else {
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
        (muu, mvv, muv)
    };
    if ![muu, mvv, muv].iter().all(|k| k.is_finite()) {
        return Err(deg_error());
    }
    // Taylor at the barycentric UV point cancels all linear terms.
    // 2|du dv| <= du²+dv². Allocate <=tol/2 to parametric interpolation.
    let step = |m: f64| if m == 0. { 1. } else { (0.5 * t / m).sqrt() };
    let us = surface_grid(&u, s.degree_u, s.num_u, step(muu + muv))?;
    let vs = surface_grid(&v, s.degree_v, s.num_v, step(mvv + muv))?;
    Ok((local, origin, us, vs))
}

fn trimmed_patch_display(b: &BrepBodyV2, t: f64) -> Result<BodyDisplay, BrepV2Error> {
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        unreachable!()
    };
    let rims = if super::spline_trim::candidate(b) {
        super::spline_trim::display(b, t)?
    } else {
        super::surface_trim::loops(b, f)?
    };
    if super::spline_trim::candidate(b) {
        let cp = |i: usize| s.control_points[i].pos;
        let twist = (cp(3) - cp(2) - cp(1) + cp(0)).length();
        let steps = if super::spline_trim::bilinear(s) {
            None
        } else {
            let (_, _, us, vs) = spline_grid_plan(s, t)?;
            Some([us[1] - us[0], vs[1] - vs[0]])
        };
        let triangles = super::spline_trim::strips(&rims, twist, t, steps, MAX_TRIANGLES)?;
        let mut mesh = display_mesh(&b.id);
        let flip = f.orientation == Orientation::Reversed;
        for tri in &triangles {
            let base = mesh.positions.len() as u32;
            for &[u, v] in tri {
                let (p, du, dv) = s.derivatives(u, v);
                let n = du.cross(dv).normalize();
                mesh.positions.push(packed(p, t)?);
                mesh.normals.push((if flip { -n } else { n }).to_f32());
            }
            let mut indices = [base, base + 1, base + 2];
            if flip {
                indices.swap(1, 2);
            }
            mesh.indices.extend(indices);
        }
        return finish(b, mesh, vec![f.id.clone(); triangles.len()], t);
    }
    let regions = super::surface_trim::display_regions(rims)?;
    let (local, origin, us, vs) = spline_grid_plan(s, t)?;
    if us.len() - 1 > MAX_TRIANGLES / 2 / (vs.len() - 1) {
        return Err(deg("trim grid exceeds display budget"));
    }
    let mut mesh = display_mesh(&b.id);
    let mut ids = vec![];
    let flip = f.orientation == Orientation::Reversed;

    // spline_grid_plan reparameterizes both knot axes to [0,1].
    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    for mut r in regions {
        for p in &mut r {
            *p = [(p[0] - u0) / (u1 - u0), (p[1] - v0) / (v1 - v0)];
        }
        let interval = |axis: usize, grid: &[f64]| {
            let lo = r.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
            let hi = r.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
            let first = grid.partition_point(|&p| p <= lo) - 1;
            let last = grid.partition_point(|&p| p < hi);
            first..=last
        };
        let ur = interval(0, &us);
        let vr = interval(1, &vs);
        for u in us[ur].windows(2) {
            for v in vs[vr.clone()].windows(2) {
                let mut ring = r.clone();
                let rect = [[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]];
                for i in 0..4 {
                    ring = super::surface_trim::clip(&ring, rect[i], rect[(i + 1) % 4]);
                }
                if ring.len() < 3 {
                    continue;
                }
                let base = mesh.positions.len();
                for &[a, z] in &ring {
                    let (p, du, dv) = local.derivatives(a, z);
                    let n = du.cross(dv).normalize();
                    let xyz = packed(
                        raster_rebase(origin, p, t)
                            .ok_or_else(|| deg("trim position exceeds tolerance"))?,
                        t,
                    )?;
                    // Clipping a valid trim at a nearly coincident grid
                    // boundary can create two distinct UV corners which
                    // represent the same f32 display point. Each position
                    // has already passed the packing error budget. Coalesce
                    // only adjacent identical raster corners; do not move
                    // the exact trim, accept inverted triangles, or invent
                    // any vertices.
                    if mesh.positions.len() > base && mesh.positions.last() == Some(&xyz) {
                        continue;
                    }
                    mesh.positions.push(xyz);
                    mesh.normals.push((if flip { -n } else { n }).to_f32());
                }
                if mesh.positions.len() > base + 1
                    && mesh.positions.last() == Some(&mesh.positions[base])
                {
                    mesh.positions.pop();
                    mesh.normals.pop();
                }
                let len = mesh.positions.len() - base;
                if len < 3 {
                    // This clipped cell has no positive raster area. Its
                    // collapsed corners remain represented by adjacent cells.
                    mesh.positions.truncate(base);
                    mesh.normals.truncate(base);
                    continue;
                }
                let base = base as u32;
                for i in 1..len as u32 - 1 {
                    if ids.len() == MAX_TRIANGLES {
                        return Err(deg("trim exceeds display budget"));
                    }
                    let mut tri = [base, base + i, base + i + 1];
                    if flip {
                        tri.swap(1, 2)
                    }
                    mesh.indices.extend(tri);
                    ids.push(f.id.clone());
                }
            }
        }
    }
    if ids.is_empty() {
        return Err(deg("trimmed face collapsed at f32 display precision"));
    }
    finish(b, mesh, ids, t)
}

#[derive(Clone, Copy)]
struct WallEndLimit {
    forward: [Vec3; 2],
    ruling: Vec3,
}

impl WallEndLimit {
    fn normal(self, v: f64) -> Vec3 {
        self.forward[0].lerp(self.forward[1], v).cross(self.ruling).normalize()
    }
}

// Only called for a validated curve wall. Its single-span positive rational
// U basis and identical paired weights make each V section a rational Bezier
// with the same weights and linearly interpolated poles. If the first k poles
// coincide on BOTH rails, the first nonzero Taylor coefficient points from
// the endpoint to pole k, times a positive scalar. Reverse that difference
// at the terminal end to retain the increasing-U orientation. V remains the
// actual endpoint ruling, even when authored translation rounded differently
// at other poles. No sampled or invented normal is used at the boundary.
fn wall_end_limit(s: &crate::NurbsSurface, terminal: bool) -> Option<WallEndLimit> {
    if s.degree_v != 1 || s.num_v != 2 || s.knots_v.as_slice() != [0., 0., 1., 1.]
        || s.degree_u < 2 || s.num_u != s.degree_u + 1
    {
        return None;
    }
    let (lo, hi) = (s.knots_u[0], *s.knots_u.last()?);
    if lo >= hi || s.knots_u.len() != 2 * s.num_u
        || !s.knots_u[..s.num_u].iter().all(|&u| u == lo)
        || !s.knots_u[s.num_u..].iter().all(|&u| u == hi)
    {
        return None;
    }
    if s.control_points.chunks_exact(2).any(|p| p[0].weight != p[1].weight || p[0].weight <= 0.0) {
        return None;
    }
    let pair = |i: usize| {
        let i = if terminal { s.num_u - 1 - i } else { i };
        [s.control_points[2 * i].pos, s.control_points[2 * i + 1].pos]
    };
    let end = pair(0);
    if pair(1) != end {
        return None;
    }
    let next = (2..s.num_u).map(pair).find(|p| *p != end)?;
    if next[0] == end[0] || next[1] == end[1] {
        return None;
    }
    let direction = if terminal { -1. } else { 1. };
    Some(WallEndLimit {
        forward: [(next[0] - end[0]) * direction, (next[1] - end[1]) * direction],
        ruling: end[1] - end[0],
    })
}

fn draw_spline_grid(
    local: &crate::NurbsSurface,
    origin: Vec3,
    id: &BodyId,
    orientation: Orientation,
    t: f64,
    us: &[f64],
    vs: &[f64],
    canonical_side: Option<(usize, &[[f32; 3]])>,
) -> Result<TriMesh, BrepV2Error> {
    draw_spline_grid_with_wall_ends(local, origin, id, orientation, t, us, vs, canonical_side, [None; 2])
}

fn draw_spline_grid_with_wall_ends(
    local: &crate::NurbsSurface,
    origin: Vec3,
    id: &BodyId,
    orientation: Orientation,
    t: f64,
    us: &[f64],
    vs: &[f64],
    canonical_side: Option<(usize, &[[f32; 3]])>,
    wall_ends: [Option<WallEndLimit>; 2],
) -> Result<TriMesh, BrepV2Error> {
    if us.len() - 1 > MAX_TRIANGLES / 2 / (vs.len() - 1) {
        return Err(deg(
            "NURBS surface requires too many triangles at tolerance",
        ));
    }
    let mut mesh = display_mesh(id);
    let flip = orientation == Orientation::Reversed;
    for (i, &a) in us.iter().enumerate() {
        for (j, &z) in vs.iter().enumerate() {
            let (p, x, y) = local.derivatives(a, z);
            let end = if i == 0 { wall_ends[0] } else if i + 1 == us.len() { wall_ends[1] } else { None };
            let n = end.map_or_else(|| x.cross(y).normalize(), |limit| limit.normal(z));
            if n == Vec3::zero() {
                return Err(deg(
                    "singular NURBS normal; refusing an invented fallback normal",
                ));
            }
            let source = raster_rebase(origin, p, t)
                .ok_or_else(|| deg("spline position restoration exceeds chord tolerance budget"))?;
            let position = if let Some((_, common)) = canonical_side.filter(|(side, _)| *side == j)
            {
                let q = common[i];
                let gap = Vec3::from_f32(q).distance(source);
                if !gap.is_finite() || gap > t * 0.25 {
                    return Err(deg("shared ridge display rounding exceeds tolerance"));
                }
                q
            } else {
                packed(source, t)?
            };
            mesh.positions.push(position);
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

/// Same discriminator as the shared strict polar validator. The public
/// entry point has already run it; no independently inferred trim maps.
fn is_polar_sector(b: &BrepBodyV2) -> bool {
    b.faces.len() == 5
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 1
        && b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count()
            == 2
}

#[derive(Clone, Copy)]
struct PolarSample {
    key: usize,
    xyz: [f32; 3],
}
fn packed_key(xyz: [f32; 3]) -> [u32; 3] {
    xyz.map(|f| if f == 0. { 0 } else { f.to_bits() })
}
struct PolarDisplay {
    mesh: TriMesh,
    keys: Vec<usize>,
    faces: Vec<FaceId>,
}
impl PolarDisplay {
    fn push(&mut self, p: PolarSample, n: Vec3) -> u32 {
        let i = self.mesh.positions.len() as u32;
        self.mesh.positions.push(p.xyz);
        self.mesh.normals.push(n.to_f32());
        self.keys.push(p.key);
        i
    }
    fn triangle(&mut self, mut tri: [u32; 3], f: &Face, swap: bool) -> Result<(), BrepV2Error> {
        if swap {
            tri.swap(0, 2);
        }
        let [a, c, d] = tri.map(|i| Vec3::from_f32(self.mesh.positions[i as usize]));
        let n = tri
            .into_iter()
            .map(|i| Vec3::from_f32(self.mesh.normals[i as usize]))
            .fold(Vec3::zero(), |s, n| s + n);
        let area = (c - a).cross(d - a).dot(n);
        if !area.is_finite() || area <= 0. {
            return Err(deg("rounded polar triangle collapsed or inverted"));
        }
        self.mesh.indices.extend(tri);
        self.faces.push(f.id.clone());
        Ok(())
    }
    fn finish(
        mut self,
        b: &BrepBodyV2,
        samples: &[Vec<PolarSample>],
    ) -> Result<(BodyDisplay, Vec<usize>), BrepV2Error> {
        use std::collections::{BTreeMap, BTreeSet};
        let mut pairs = BTreeMap::new();
        let mut completed = BTreeSet::new();
        let mut seams = BTreeSet::new();
        let edge = |a: usize, z: usize| (a.min(z), a.max(z));
        for (tri, face) in self.mesh.indices.chunks_exact(3).zip(&self.faces) {
            let [a, c, d] = std::array::from_fn(|i| self.keys[tri[i] as usize]);
            for (a, z) in [(a, c), (c, d), (d, a)] {
                let k = edge(a, z);
                if a == z || completed.contains(&k) {
                    return Err(deg("polar display has a nonmanifold semantic segment"));
                }
                if let Some((direct, other)) = pairs.remove(&k) {
                    if direct == (a < z) {
                        return Err(deg("polar seam orientation does not cancel"));
                    }
                    if other != face {
                        seams.insert(k);
                    }
                    completed.insert(k);
                } else {
                    pairs.insert(k, (a < z, face));
                }
            }
        }
        if !pairs.is_empty() {
            return Err(deg("polar display has an unmatched semantic segment"));
        }
        let mut ids = Vec::new();
        let mut packed_to_key = BTreeMap::new();
        for (e, ps) in b.edges.iter().zip(samples) {
            for p in ps {
                if packed_to_key
                    .insert(packed_key(p.xyz), p.key)
                    .is_some_and(|k| k != p.key)
                {
                    return Err(deg("distinct polar samples alias after f32 packing"));
                }
            }
            for q in ps.windows(2) {
                if !seams.remove(&edge(q[0].key, q[1].key)) {
                    return Err(deg("polar display missing a canonical source seam"));
                }
                self.mesh.edges.extend([q[0].xyz, q[1].xyz]);
                ids.push(e.id.clone());
            }
        }
        if !seams.is_empty() {
            return Err(deg("polar display has a synthetic face seam"));
        }
        Ok((
            BodyDisplay {
                placement: b.placement,
                mesh: self.mesh,
                triangle_face_ids: self.faces,
                edge_segment_ids: ids,
            },
            self.keys,
        ))
    }
}

fn face_coedges<'a>(b: &'a BrepBodyV2, f: &Face) -> Result<Vec<&'a Coedge>, BrepV2Error> {
    if !f.inner_loops.is_empty() {
        return Err(unsupported(
            "tessellate_surface",
            "polar face has additional trims",
        ));
    }
    let r = b
        .loops
        .iter()
        .find(|r| Some(&r.id) == f.outer_loop.as_ref())
        .ok_or_else(|| deg("missing polar loop"))?;
    r.coedges
        .iter()
        .map(|id| {
            b.coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| deg("missing polar coedge"))
        })
        .collect()
}
fn polar_edge_index(b: &BrepBodyV2, c: &Coedge) -> Result<usize, BrepV2Error> {
    b.edges
        .iter()
        .position(|e| e.id == c.edge)
        .ok_or_else(|| deg("missing polar edge"))
}
fn polar_weight_ratio(points: &[crate::ControlPoint]) -> f64 {
    let hi = points.iter().map(|p| p.weight).fold(0., f64::max);
    let lo = points
        .iter()
        .map(|p| p.weight)
        .fold(f64::INFINITY, f64::min);
    hi / lo
}

/// On a normalized Bernstein span, C=N/W with max ||P_i-P0|| <= R
/// and weight ratio K. Bernstein derivative controls and W>=w_min give
/// ||C'||<=3 p R K and ||C''||<=12 p² R K². Use a larger bound for
/// f64 roundoff. The same uniform normalized parameters drive both rims,
/// the natural wall U axis and the cap coedge traversal; cap pcurves are
/// never independently resampled.
fn polar_curve_bound(points: &[crate::ControlPoint]) -> f64 {
    let k = polar_weight_ratio(points);
    let r = points
        .iter()
        .map(|p| p.pos.distance(points[0].pos))
        .fold(0., f64::max);
    let d = (points.len() - 1) as f64;
    16. * d * d * r * (1. + k * k)
}
fn polar_normalized_curve(e: &Edge) -> Result<Option<crate::NurbsCurve>, BrepV2Error> {
    let Curve3D::NurbsCurve { curve } = &e.curve else {
        if matches!(e.curve, Curve3D::Line { .. }) {
            return Ok(None);
        }
        return Err(unsupported("tessellate_surface", "non-Bézier polar rim"));
    };
    let p = curve.degree;
    if !(2..=8).contains(&p)
        || curve.control_points.len() != p + 1
        || curve.knots.len() != 2 * (p + 1)
        || (e.domain.min, e.domain.max) != curve.domain()
        || curve.knots[..=p].iter().any(|k| *k != e.domain.min)
        || curve.knots[p + 1..].iter().any(|k| *k != e.domain.max)
    {
        return Err(unsupported(
            "tessellate_surface",
            "expected one compatible bounded Bézier span",
        ));
    }
    let mut c = curve.clone();
    c.knots[..=p].fill(0.);
    c.knots[p + 1..].fill(1.);
    let w = c.control_points.iter().map(|p| p.weight).fold(0., f64::max);
    for p in &mut c.control_points {
        p.weight /= w;
    }
    c.validate()?;
    Ok(Some(c))
}

fn polar_display_core(
    b: &BrepBodyV2,
    skin: &Face,
    t: f64,
) -> Result<(BodyDisplay, Vec<usize>), BrepV2Error> {
    let Surface3D::NurbsSurface { surface: s } = &skin.surface else {
        return Err(deg("polar wall is missing"));
    };
    let g = 1e-9_f64.min(t / 64.);
    super::measure::full_tensor_face(b, skin, s, "tessellate_surface")?;
    if s.degree_v != 1
        || s.num_v != 2
        || !(2..=8).contains(&s.degree_u)
        || s.num_u != s.degree_u + 1
    {
        return Err(unsupported(
            "tessellate_surface",
            "expected validated translational polar wall",
        ));
    }
    let curves = b
        .edges
        .iter()
        .map(polar_normalized_curve)
        .collect::<Result<Vec<_>, _>>()?;
    if curves.iter().flatten().count() != 2 {
        return Err(unsupported(
            "tessellate_surface",
            "expected two compatible polar rim edges",
        ));
    }
    let rows = [0, 1].map(|i| {
        s.control_points
            .chunks_exact(2)
            .map(|p| p[i])
            .collect::<Vec<_>>()
    });
    let cp = rows
        .iter()
        .map(|r| r.as_slice())
        .chain(curves.iter().flatten().map(|c| c.control_points.as_slice()));
    let mut max_bound: f64 = 0.;
    for p in cp {
        let k = polar_weight_ratio(p);
        let scale = p.iter().map(|p| p.pos.length()).fold(0., f64::max);
        let loss = 4096. * f64::EPSILON * (p.len() as f64) * k * scale;
        if !loss.is_finite() || k > 64. || loss > t / 32. {
            return Err(deg(
                "polar control conditioning exceeds chord precision budget",
            ));
        }
        max_bound = max_bound.max(polar_curve_bound(p));
    }
    // For one grid interval of length h, the two endpoint interpolation
    // error is <=M h²/8. Allocate <=t/8 (with conservatively enlarged M).
    let n = count(1., (t / max_bound).sqrt(), 1)?;
    if n > 16384 {
        return Err(deg("polar display exceeds segment budget"));
    }
    let vertex = |id: &VertexId| {
        b.vertices
            .iter()
            .position(|v| &v.id == id)
            .ok_or_else(|| deg("missing polar vertex"))
    };
    let mut anchors = b.vertices.iter().map(|v| v.position).collect::<Vec<_>>();
    // Anchor every curved endpoint once to its untrimmed endpoint control;
    // the validator bounded both it and each incident line to their common
    // VertexId by g. Snap neither analytic geometry nor the caller's data.
    let mut assigned = std::collections::BTreeSet::new();
    for (e, c) in b.edges.iter().zip(&curves) {
        if let Some(c) = c {
            for (j, p) in [
                (vertex(&e.start)?, c.control_points[0].pos),
                (vertex(&e.end)?, c.control_points[c.degree].pos),
            ] {
                if !assigned.insert(j) {
                    return Err(deg("polar rims share an unexpected endpoint"));
                }
                if !((p - b.vertices[j].position).length() <= g) {
                    return Err(deg("polar canonical endpoint exceeds geometric fit budget"));
                }
                anchors[j] = p;
            }
        }
    }
    let endpoints = anchors
        .into_iter()
        .enumerate()
        .map(|(key, p)| {
            Ok(PolarSample {
                key,
                xyz: packed(p, t)?,
            })
        })
        .collect::<Result<Vec<_>, BrepV2Error>>()?;
    let mut key = endpoints.len();
    let mut samples = Vec::with_capacity(b.edges.len());
    for (e, c) in b.edges.iter().zip(&curves) {
        let mut a = vec![endpoints[vertex(&e.start)?]];
        if let Some(c) = c {
            for i in 1..n {
                a.push(PolarSample {
                    key,
                    xyz: packed(c.evaluate(i as f64 / n as f64), t)?,
                });
                key += 1;
            }
        }
        a.push(endpoints[vertex(&e.end)?]);
        samples.push(a);
    }

    let mut result = PolarDisplay {
        mesh: display_mesh(&b.id),
        keys: vec![],
        faces: vec![],
    };
    // Read the actual two natural U sides. Standardized direction within
    // this strip is increasing surface U, even when a source EdgeId has
    // opposite direction or its cap use traverses the edge backwards.
    let mut rim = [None; 2];
    for c in face_coedges(b, skin)? {
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(deg("missing natural wall side"));
        };
        if start[1] == end[1] && start[0] != end[0] {
            let j = usize::from(start[1] == skin.domain.v.max);
            let ei = polar_edge_index(b, c)?;
            let reverse = (c.orientation == Orientation::Forward) != (end[0] > start[0]);
            if curves[ei].is_none() || rim[j].replace((ei, reverse)).is_some() {
                return Err(deg("invalid canonical wall rim assignment"));
            }
        }
    }
    let [Some((l, rev_l)), Some((h, rev_h))] = rim else {
        return Err(deg("missing canonical wall rim"));
    };
    let low = |i| samples[l][if rev_l { n - i } else { i }];
    let high = |i| samples[h][if rev_h { n - i } else { i }];
    let reverse = skin.orientation == Orientation::Reversed;
    let d = s.control_points[1].pos - s.control_points[0].pos;
    let c = curves[l]
        .as_ref()
        .ok_or_else(|| deg("missing low canonical rim curve"))?;
    let mut strip = Vec::new();
    for i in 0..=n {
        let x = i as f64 / n as f64;
        let a = c.derivative(if rev_l { 1. - x } else { x });
        let norm = a.cross(d).normalize() * if reverse != rev_l { -1. } else { 1. };
        let m = norm.length();
        if !m.is_finite() || m == 0. {
            return Err(deg("singular polar wall normal"));
        }
        strip.push([result.push(low(i), norm), result.push(high(i), norm)]);
    }
    for i in 0..n {
        let shift = |j| Vec3::from_f32(high(j).xyz) - Vec3::from_f32(low(j).xyz);
        // Since the true skin is affine in V, row interpolants form a
        // bilinear quad. Its difference from the two affine triangles is
        // at most ||D1-D0||/4, computed on the actual packed corners.
        // Allow t/8 here. Row chord (t/8), largest whole-curve lift
        // discrepancy (g), endpoint unification (2g), precision guard
        // and packing (t/4) together fit strictly below t.
        if !((shift(i + 1) - shift(i)).length() <= t / 2.) {
            return Err(deg("rounded polar strip twist exceeds chord budget"));
        }
        let ([a, c], [z, d]) = (strip[i], strip[i + 1]);
        result.triangle([a, z, d], skin, reverse)?;
        result.triangle([a, d, c], skin, reverse)?;
    }

    for f in b.faces.iter().filter(|f| f.id != skin.id) {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(deg("polar wall companion is not planar"));
        };
        let sign = if f.orientation == Orientation::Forward {
            1.
        } else {
            -1.
        };
        let normal = frame.normal * sign;
        let cs = face_coedges(b, f)?;
        let asc = |co: &Coedge| co.orientation == Orientation::Forward;
        let head = |co: &Coedge| -> Result<PolarSample, BrepV2Error> {
            let s = &samples[polar_edge_index(b, co)?];
            Ok(s[if asc(co) { 0 } else { s.len() - 1 }])
        };
        let rim = cs
            .iter()
            .position(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }));
        if let Some(j) = rim {
            if cs.len() != 3 {
                return Err(deg("unexpected polar cap trim count"));
            }
            let a = cs[j];
            let q = &samples[polar_edge_index(b, a)?];
            if q.len() != n + 1 {
                return Err(deg("cap references a noncanonical rim"));
            }
            let at = |i| q[if asc(a) { i } else { n - i }];
            let apex = head(cs[(j + 2) % 3])?;
            let v = Vec3::from_f32(apex.xyz);
            let ray = |p: PolarSample| -> Vec3 {
                let d = Vec3::from_f32(p.xyz) - v;
                Vec3::new(d.dot(frame.x_axis), d.dot(frame.y_axis) * sign, 0.)
            };
            let old0 = ray(at(0));
            let last = ray(at(n));
            let axis = old0.normalize() + last.normalize();
            let det = |a: Vec3, b: Vec3| a.cross(b).z;
            // Require the packed disk to remain a strict monotone fan in
            // one open half-plane. This prevents an inverted/substituted
            // winding or fan overlap even when individual edges survive.
            let inside = |a: Vec3| a.dot(axis) > 0.;
            if det(old0, last) <= 0. || !inside(old0) || !inside(last) {
                return Err(deg("rounded polar cap exceeds its certified wedge"));
            }
            let center = result.push(apex, normal);
            let mut prev = result.push(at(0), normal);
            let mut old = old0;
            for i in 1..=n {
                let p = at(i);
                let v = ray(p);
                if !inside(v) || det(old, v) <= 0. {
                    return Err(deg("rounded polar cap no longer has monotone angles"));
                }
                let ix = result.push(p, normal);
                result.triangle([center, prev, ix], f, false)?;
                prev = ix;
                old = v;
            }
        } else {
            let [a, c, d, e] = cs.as_slice() else {
                return Err(deg("unexpected polar planar wall trim count"));
            };
            let ps = [head(a)?, head(c)?, head(d)?, head(e)?];
            let [a, c, d, e] = ps.map(|p| Vec3::from_f32(p.xyz));
            let quad = [a, c, d, e];
            if (0..4).any(|j| {
                (quad[(j + 1) % 4] - quad[j])
                    .cross(quad[(j + 2) % 4] - quad[(j + 1) % 4])
                    .dot(normal)
                    <= 0.
            }) {
                return Err(deg(
                    "rounded polar wall no longer projects to a convex quadrilateral",
                ));
            }
            let [a, c, d, e] = ps.map(|p| result.push(p, normal));
            result.triangle([a, c, d], f, false)?;
            result.triangle([a, d, e], f, false)?;
        }
    }
    result.finish(b, &samples)
}

#[path = "tessellate_ruled_strip.rs"]
mod ruled_strip_display;

#[path = "tessellate_closed_ridge.rs"]
mod closed_ridge_display;

// A common angular grid for every cross section avoids cracks at frustum
// joins. Mesh faces are derived display data; the exact profile remains in B-Rep.
fn profile_display(
    b: &BrepBodyV2,
    p: &super::fillet::edge_chamfer::AxialProfile<'_>,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    let r = p.bands.iter().map(|q| q.r0.max(q.r1)).fold(0., f64::max);
    let n = count(TAU, (4. * tol / r).sqrt().min(FRAC_PI_2), 4)?;
    if p.bands.len() >= MAX_TRIANGLES / 2 || n > MAX_TRIANGLES / (2 * (p.bands.len() + 1)) {
        return Err(deg("axial band display exceeds mesh budget"));
    }
    let frame = p.frame;
    let mut mesh = display_mesh(&b.id);
    let mut ids = Vec::new();
    let mut add = |vs: [Vec3; 3], ns: [Vec3; 3], id: &FaceId| -> Result<(), BrepV2Error> {
        let start = mesh.positions.len() as u32;
        for (v, n) in vs.into_iter().zip(ns) {
            mesh.positions.push(packed(v, tol)?);
            mesh.normals.push(n.to_f32());
        }
        mesh.indices.extend([start, start + 1, start + 2]);
        ids.push(id.clone());
        Ok(())
    };
    let dir = |i: usize| {
        let (s, c) = (TAU * (i % n) as f64 / n as f64).sin_cos();
        frame.x_axis * c + frame.y_axis * s
    };
    for i in 0..n {
        let a = dir(i);
        let z = dir(i + 1);
        for q in &p.bands {
            let low = frame.origin + frame.normal * q.lo;
            let high = frame.origin + frame.normal * q.hi;
            let normal = |d: Vec3| (d * (q.hi - q.lo) - frame.normal * (q.r1 - q.r0)).normalize();
            let (u, v, w, x) = (
                low + a * q.r0,
                low + z * q.r0,
                high + z * q.r1,
                high + a * q.r1,
            );
            add([u, v, w], [normal(a), normal(z), normal(z)], &q.face.id)?;
            add([u, w, x], [normal(a), normal(z), normal(a)], &q.face.id)?;
        }
        let lo = &p.bands[0];
        let hi = p.bands.last().unwrap();
        let low = frame.origin + frame.normal * lo.lo;
        let high = frame.origin + frame.normal * hi.hi;
        add(
            [low, low + z * lo.r0, low + a * lo.r0],
            [-frame.normal; 3],
            &p.caps[0].id,
        )?;
        add(
            [high, high + a * hi.r1, high + z * hi.r1],
            [frame.normal; 3],
            &p.caps[1].id,
        )?;
    }
    // Reuse the very same angular samples for the physical rim wires. The
    // smaller ring otherwise gets fewer segments, no longer matching its faces.
    check_draw_triangles(&mesh)?;
    let mut edge_segment_ids = Vec::new();
    for edge in &b.edges {
        if let Curve3D::Circle { frame: c, radius } = edge.curve {
            let orientation = if c.normal == frame.normal { 1 } else { -1 };
            let pt = |i: usize| {
                let k = if orientation == 1 {
                    i % n
                } else {
                    (n - i % n) % n
                };
                packed(c.origin + dir(k) * radius, tol)
            };
            for i in 0..n {
                let a = pt(i)?;
                let z = pt(i + 1)?;
                if a == z {
                    return Err(deg("f32 projection collapsed an axial ring segment"));
                }
                mesh.edges.extend([a, z]);
                edge_segment_ids.push(edge.id.clone());
            }
        } else {
            let (points, owners) = tessellate_wires(std::slice::from_ref(edge), tol)?;
            mesh.edges.extend(points);
            edge_segment_ids.extend(owners);
        }
    }
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids: ids,
        edge_segment_ids,
    })
}

#[path = "tessellate_oblique_cylinder.rs"]
mod oblique_cylinder_display;

#[path = "tessellate_curved_graph.rs"]
mod curved_graph_display;

#[path = "tessellate_level_oculus.rs"]
mod level_oculus_display;

#[path = "tessellate_height_partition.rs"]
mod height_partition_display;

// Common angular stations are evaluated on each exact mitre conic exactly
// once and shared by its two owning rolling faces.
fn rim_display(b:&BrepBodyV2,t:f64,p:super::fillet::edge_fillet_rim::Proof)->Result<BodyDisplay,BrepV2Error>{
    let r=&p.rim;let n=r.bottom.len();
    let max_radius=r.mitres.iter().map(|m|m.length()*r.radius).fold(r.radius,f64::max);
    let steps=count(FRAC_PI_2,(4.*t/max_radius).sqrt().min(FRAC_PI_2),2)?;
    if n.saturating_mul(2*steps+4)>MAX_TRIANGLES{return Err(deg("rim display budget exceeded"))}
    let mut mesh=display_mesh(&b.id);let mut ids=Vec::new();
    let mut face=|positions:&[Vec3],normals:&[Vec3],triangles:&[[usize;3]],id:&FaceId|->Result<(),BrepV2Error>{
        let base=mesh.positions.len() as u32;
        for (pos,normal) in positions.iter().zip(normals){
            mesh.positions.push(packed(*pos,t)?);mesh.normals.push(normal.to_f32());
        }
        for tri in triangles{mesh.indices.extend(tri.map(|i|base+i as u32));ids.push(id.clone());}
        Ok(())
    };
    let lower=(0..n).rev().map(|i|r.bottom[i]).collect::<Vec<_>>();
    let upper=(0..n).map(|i|r.points(i)[2]).collect::<Vec<_>>();
    let fan=(1..n-1).map(|i|[0,i,i+1]).collect::<Vec<_>>();
    face(&lower,&vec![-r.normal;n],&fan,&p.faces[0])?;
    face(&upper,&vec![r.normal;n],&fan,&p.faces[1])?;
    let stations=(0..n).map(|i|(0..=steps).map(|k|if k==0{r.points(i)[0]}else if k==steps{r.points(i)[2]}else{r.seam(i,FRAC_PI_2*k as f64/steps as f64)}).collect::<Vec<_>>()).collect::<Vec<_>>();
    for i in 0..n{
        let j=(i+1)%n;
        face(&[r.bottom[i],r.bottom[j],stations[j][0],stations[i][0]],&[r.sides[i];4],&[[0,1,2],[0,2,3]],&p.faces[i+2])?;
    }
    for i in 0..n{
        let j=(i+1)%n;let mut positions=Vec::new();let mut normals=Vec::new();let mut triangles=Vec::new();
        for k in 0..=steps {
            let (s,c)=(FRAC_PI_2*k as f64/steps as f64).sin_cos();
            let normal=r.sides[i]*c+r.normal*s;
            positions.extend([stations[i][k],stations[j][k]]);normals.extend([normal,normal]);
            if k<steps{let a=k*2;triangles.extend([[a,a+1,a+3],[a,a+3,a+2]])}
        }
        face(&positions,&normals,&triangles,&p.faces[n+2+i])?;
    }
    finish(b,mesh,ids,t)
}
