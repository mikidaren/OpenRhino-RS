//! Certified variable *normal-section* radius. This is not the envelope of
//! unequal rolling spheres. The separately certified spherical contacts
//! are not stitched into this closed edge edit.
use crate::brep::v2::{sweep_extrude::create_loft, validate, *};
use crate::{ControlPoint, NurbsCurve};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "variable section-radius fillet";
const CORNER: &str = "spherical fillet corner";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionRadiusLawV2 {
    /// Radius at the source master edge start, not face traversal start.
    pub start_radius: f64,
    pub end_radius: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionFilletSkinV2 {
    pub skin: BrepBodyV2,
    pub source_edge: TopologyRef,
    /// Each tangent rail's actual supported owner, in rail order.
    pub supports: [(FaceId, EdgeId); 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct SphericalSupportV2 {
    pub face: FaceId,
    pub point: Vec3,
    /// Finite outward normal; does not have to be unit length.
    pub outward: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SphericalCornerCertificateV2 {
    pub center: Vec3,
    pub radius: f64,
    /// Actual qualified owner and its exact point of tangency.
    pub contacts: Vec<(FaceId, Vec3)>,
}

fn invalid(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}
fn unsupported(operation: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation,
        reason: reason.into(),
    }
}
fn precision(operation: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation,
        reason: "authored geometry is not exactly representable in the certified chart".into(),
    }
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let z = s - a;
    (s, (a - (s - z)) + (b - z))
}
fn exact_sum(a: f64, b: f64, op: &'static str) -> R<f64> {
    let (s, residual) = two_sum(a, b);
    if s.is_finite() && residual == 0. {
        Ok(s)
    } else {
        Err(precision(op))
    }
}
// The rounded sum cannot cross a representable comparison threshold. Only
// equality needs the error-free residual; no rounded distance is materialized
// as a geometry coefficient.
fn sum_cmp(a: f64, b: f64, threshold: f64) -> Ordering {
    let (s, residual) = two_sum(a, b);
    if s < threshold || (s == threshold && residual < 0.) {
        Ordering::Less
    } else if s > threshold || (s == threshold && residual > 0.) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}
fn exact_mul(a: f64, b: f64, op: &'static str) -> R<f64> {
    let p = a * b;
    // Keep both product and residual comfortably out of the subnormal range.
    // This is a sufficient admission bound, not a document units limit.
    let admitted = |x: f64| x == 0. || (2f64.powi(-200)..=2f64.powi(200)).contains(&x.abs());
    if admitted(a) && admitted(b) && p.is_finite() && a.mul_add(b, -p) == 0. {
        Ok(p)
    } else {
        Err(precision(op))
    }
}
fn exact_add(a: Vec3, b: Vec3, op: &'static str) -> R<Vec3> {
    Ok(Vec3::new(
        exact_sum(a.x, b.x, op)?,
        exact_sum(a.y, b.y, op)?,
        exact_sum(a.z, b.z, op)?,
    ))
}
fn exact_dot(a: Vec3, b: Vec3, op: &'static str) -> R<f64> {
    exact_sum(
        exact_sum(exact_mul(a.x, b.x, op)?, exact_mul(a.y, b.y, op)?, op)?,
        exact_mul(a.z, b.z, op)?,
        op,
    )
}
fn exact_cross(a: Vec3, b: Vec3, op: &'static str) -> R<Vec3> {
    let det = |x, y, u, v| exact_sum(exact_mul(x, y, op)?, -exact_mul(u, v, op)?, op);
    Ok(Vec3::new(
        det(a.y, b.z, a.z, b.y)?,
        det(a.z, b.x, a.x, b.z)?,
        det(a.x, b.y, a.y, b.x)?,
    ))
}
fn cardinal(v: Vec3) -> Option<(usize, f64)> {
    let a = xyz(v);
    (0..3).find_map(|i| {
        (a[i].abs() == 1. && (0..3).all(|j| i == j || a[j] == 0.)).then_some((i, a[i]))
    })
}
fn range_check(t: f64) -> R<()> {
    if !(t.is_finite() && t > 0.) {
        Err(invalid("tolerance", "expected finite positive length"))
    } else {
        Ok(())
    }
}
fn smaller_than_tol(a: Vec3, b: Vec3, t: f64, op: &'static str) -> R<bool> {
    let d = xyz(exact_add(a, -b, op)?);
    Ok(d.into_iter().all(|d| d.abs() <= t))
}

/// Verify a common sphere tangent to three or four distinct support planes
/// meeting at an authored vertex. The center is a supplied proof candidate,
/// not a fit. Normal scale is certified exactly, all contacts are representable
/// and on their own plane, and at least one normal triple is independent.
pub fn certify_spherical_corner(
    vertex: Vec3,
    supports: &[SphericalSupportV2],
    center: Vec3,
    radius: f64,
    tolerance: f64,
) -> R<SphericalCornerCertificateV2> {
    range_check(tolerance)?;
    if !(radius.is_finite() && radius > tolerance) {
        return Err(invalid(
            "radius",
            "expected positive radius above tolerance",
        ));
    }
    if !(3..=4).contains(&supports.len())
        || supports
            .iter()
            .map(|s| &s.face)
            .collect::<BTreeSet<_>>()
            .len()
            != supports.len()
    {
        return Err(invalid(
            "supports",
            "expected three or four distinct owner IDs",
        ));
    }
    let vc = exact_add(center, -vertex, CORNER)?;
    let mut contacts = Vec::new();
    let mut full_rank = false;
    for (i, s) in supports.iter().enumerate() {
        let n = s.outward;
        let sq = exact_dot(n, n, CORNER)?;
        if sq <= 0. {
            return Err(unsupported(CORNER, "zero support normal"));
        }
        let len = sq.sqrt();
        if exact_mul(len, len, CORNER)? != sq {
            return Err(unsupported(
                CORNER,
                "support normal has no exactly representable length",
            ));
        }
        if exact_dot(n, exact_add(vertex, -s.point, CORNER)?, CORNER)? != 0.
            || exact_dot(n, vc, CORNER)? != -exact_mul(radius, len, CORNER)?
        {
            return Err(unsupported(
                CORNER,
                "authored vertex, sphere and supports disagree on exact tangency",
            ));
        }
        let coordinate = |a| {
            let numerator = exact_mul(a, radius, CORNER)?;
            let q = numerator / len;
            if exact_mul(q, len, CORNER)? == numerator {
                Ok(q)
            } else {
                Err(precision(CORNER))
            }
        };
        let contact = exact_add(
            center,
            Vec3::new(coordinate(n.x)?, coordinate(n.y)?, coordinate(n.z)?),
            CORNER,
        )?;
        if exact_dot(n, exact_add(contact, -s.point, CORNER)?, CORNER)? != 0. {
            return Err(unsupported(
                CORNER,
                "the contact does not lie on its actual owner plane",
            ));
        }
        for (prior, p) in contacts.iter().enumerate() {
            let (_, p) = p;
            let c = exact_cross(supports[prior].outward, n, CORNER)?;
            if c == Vec3::zero() || smaller_than_tol(*p, contact, tolerance, CORNER)? {
                return Err(unsupported(
                    CORNER,
                    "support rays or contact points are indistinguishable",
                ));
            }
            for prev in &supports[..prior] {
                full_rank |= exact_dot(prev.outward, c, CORNER)? != 0.;
            }
        }
        contacts.push((s.face.clone(), contact));
        debug_assert_eq!(contacts.len(), i + 1);
    }
    if !full_rank {
        return Err(unsupported(
            CORNER,
            "incident support normals have no full-rank triple",
        ));
    }
    Ok(SphericalCornerCertificateV2 {
        center,
        radius,
        contacts,
    })
}

fn normal(f: &Face) -> R<Vec3> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported(OP, "support shell is not planar"));
    };
    let n = if f.orientation == Orientation::Forward {
        frame.normal
    } else {
        -frame.normal
    };
    if cardinal(n).is_none() {
        return Err(unsupported(
            OP,
            "support normals are not exact cardinal directions",
        ));
    }
    Ok(n)
}
fn support_cmp(f: &Face, p: Vec3, depth: f64) -> R<Ordering> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported(OP, "expected planar support"));
    };
    let (i, s) =
        cardinal(normal(f)?).ok_or_else(|| unsupported(OP, "uncertified support normal"))?;
    let (a, b) = (s * xyz(p)[i], -s * xyz(frame.origin)[i]);
    if !a.is_finite() || !b.is_finite() {
        return Err(precision(OP));
    }
    Ok(sum_cmp(a, b, depth))
}
fn owns(b: &BrepBodyV2, f: &Face, target: &EdgeId) -> bool {
    f.outer_loop.iter().chain(&f.inner_loops).any(|l| {
        b.loops
            .iter()
            .filter(|q| q.id == *l)
            .flat_map(|q| &q.coedges)
            .any(|id| b.coedges.iter().any(|c| c.id == *id && c.edge == *target))
    })
}
fn section(point: Vec3, r: f64, x: Vec3, y: Vec3) -> R<NurbsCurve> {
    // In homogeneous quadratic Bernstein form:
    // W=1+t² (1,1,2), X=1−t² (1,1,0), Y=2t (0,1,2).
    // The identity X²+Y²=W² proves this is a true quarter circle. The
    // Euclidean controls are the two contact points and their corner.
    Ok(NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(exact_add(point, y * (-r), OP)?, 1.),
            ControlPoint::new(point, 1.),
            ControlPoint::new(exact_add(point, x * (-r), OP)?, 2.),
        ],
        false,
    )?)
}

/// Build an exact open fillet skin with affine authored normal-section
/// radius, as a distinct B-Rep entity. Source supports and cap clearance are
/// proved on the actual closed convex planar host, which is not changed.
/// Positivity of both radii and the distinct axial stations guarantee every
/// section exists; the common weights make interpolation affine along the rail.
pub fn variable_section_fillet_skin(
    host: &BrepBodyV2,
    edge: &EdgeId,
    law: SectionRadiusLawV2,
    skin_id: BodyId,
    tolerance: f64,
) -> R<SectionFilletSkinV2> {
    range_check(tolerance)?;
    if skin_id == host.id || skin_id.0.trim().is_empty() {
        return Err(invalid(
            "skin id",
            "expected a fresh distinct skin identity",
        ));
    }
    let [r0, r1] = [law.start_radius, law.end_radius];
    if [r0, r1].iter().any(|r| !r.is_finite() || *r <= tolerance) {
        return Err(invalid(
            "radius",
            "each endpoint radius must be positive and exceed tolerance",
        ));
    }
    if sum_cmp(r0.max(r1), -r0.min(r1), tolerance) != Ordering::Greater {
        return Err(unsupported(
            OP,
            "endpoint radii do not define a distinguishable variable law",
        ));
    }
    validate::validate(host, tolerance)?;
    if host.shells.len() != 1
        || host.shells[0].kind != ShellKind::Outer
        || host.faces.len() > 64
        || host.vertices.len() > 128
    {
        return Err(unsupported(
            OP,
            "expected bounded single closed convex support shell",
        ));
    }
    let target = host
        .edges
        .iter()
        .find(|e| e.id == *edge)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
    let Curve3D::Line { start, end } = target.curve else {
        return Err(unsupported(
            OP,
            "varying normal-section radii are certified only on straight edges",
        ));
    };
    let d = exact_add(end, -start, OP)?;
    let axial = (0..3)
        .find(|&i| xyz(d)[i].abs() > tolerance && (0..3).all(|j| i == j || xyz(d)[j] == 0.))
        .ok_or_else(|| {
            unsupported(
                OP,
                "expected a distinguishable exactly cardinal source rail",
            )
        })?;
    let owners = host
        .faces
        .iter()
        .filter(|f| owns(host, f, edge))
        .collect::<Vec<_>>();
    let [fx, fy] = owners.as_slice() else {
        return Err(unsupported(OP, "requires two actual edge owners"));
    };
    let (mut fx, mut fy) = (*fx, *fy);
    let (mut x, mut y) = (normal(fx)?, normal(fy)?);
    if cardinal(x).unwrap().0 == cardinal(y).unwrap().0
        || cardinal(x).unwrap().0 == axial
        || cardinal(y).unwrap().0 == axial
    {
        return Err(unsupported(
            OP,
            "edge owners are not perpendicular planar supports transverse to the rail",
        ));
    }
    if x.cross(y).dot(d) < 0. {
        std::mem::swap(&mut x, &mut y);
        std::mem::swap(&mut fx, &mut fy);
    }
    let a = section(start, r0, x, y)?;
    let b = section(end, r1, x, y)?;
    let mut caps = [false; 2];
    for f in &host.faces {
        if !f.inner_loops.is_empty() {
            return Err(unsupported(
                OP,
                "support faces with holes are not certified",
            ));
        }
        let norm = normal(f)?;
        // Prove the host is the intersection of its authored outward
        // support halfspaces; no concave or disconnected support shortcut.
        for v in &host.vertices {
            if support_cmp(f, v.position, 0.)? == Ordering::Greater {
                return Err(unsupported(
                    OP,
                    "host is not contained by its exact outward halfspaces",
                ));
            }
        }
        let side = f.id == fx.id || f.id == fy.id;
        for (j, c) in [&a, &b].into_iter().enumerate() {
            let on_end = cardinal(norm).unwrap().0 == axial
                && support_cmp(f, c.control_points[1].pos, 0.)? == Ordering::Equal;
            if on_end {
                if caps[j] {
                    return Err(unsupported(OP, "ambiguous axial cap owner"));
                }
                caps[j] = true;
            }
            for cp in &c.control_points {
                let limit = if side || on_end { 0. } else { -tolerance };
                let at = support_cmp(f, cp.pos, limit)?;
                if (side && at == Ordering::Greater)
                    || (on_end && at != Ordering::Equal)
                    || (!side && !on_end && at != Ordering::Less)
                {
                    return Err(unsupported(
                        OP,
                        "radius law reaches an unrelated support or leaves the host",
                    ));
                }
            }
        }
    }
    if caps != [true, true] {
        return Err(unsupported(OP, "missing normal end-face support"));
    }
    let mut skin = create_loft(skin_id, &[a.clone(), b.clone()], tolerance)?;
    skin.placement = host.placement;
    validate::validate(&skin, tolerance)?;
    let corresponding = |index: usize| {
        let (p, q) = (a.control_points[index].pos, b.control_points[index].pos);
        skin.edges
            .iter()
            .find(|e| {
                matches!(e.curve,Curve3D::Line{start,end}
            if (start==p&&end==q)||(start==q&&end==p))
            })
            .map(|e| e.id.clone())
            .ok_or_else(|| {
                unsupported(OP, "analytic loft did not preserve the actual tangent rail")
            })
    };
    Ok(SectionFilletSkinV2 {
        source_edge: TopologyRef {
            body: host.id.clone(),
            entity: TopologyId::Edge(edge.clone()),
        },
        supports: [
            (fx.id.clone(), corresponding(0)?),
            (fy.id.clone(), corresponding(2)?),
        ],
        skin,
    })
}

#[cfg(test)]
#[path = "variable_fillet_tests.rs"]
mod tests;

const UNIT_SECTION: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH_CORNERS: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];

struct SectionNet {
    corners: [Vec3; 4],
    sharp: [Vec3; 2],
    x: Vec3,
    y: Vec3,
    axis: Vec3,
    radii: [f64; 2],
    length: f64,
}
fn signed_axis(d: Vec3) -> R<(Vec3, f64)> {
    let a = xyz(d);
    let (&v, i) = a
        .iter()
        .zip(0..3)
        .find(|(v, i)| **v != 0. && (0..3).all(|j| j == *i || a[j] == 0.))
        .ok_or_else(|| unsupported(OP, "tangent controls do not prove a cardinal exact radius"))?;
    let mut n = [0.; 3];
    n[i] = v.signum();
    Ok((Vec3::new(n[0], n[1], n[2]), v.abs()))
}
fn section_net(f: &Face) -> R<SectionNet> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported(OP, "missing rational section surface"));
    };
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (2, 1, 3, 2)
        || s.knots_u != [0., 0., 0., 1., 1., 1.]
        || s.knots_v != [0., 0., 1., 1.]
        || f.domain.u != UNIT_SECTION
        || f.domain.v != UNIT_SECTION
        || f.orientation != Orientation::Forward
    {
        return Err(unsupported(OP, "unsupported natural varying section chart"));
    }
    let [a, b, m, n, c, d] = s.control_points.as_slice() else {
        return Err(unsupported(OP, "missing section controls"));
    };
    if [a.weight, b.weight, m.weight, n.weight, c.weight, d.weight] != [1., 1., 1., 1., 2., 2.] {
        return Err(unsupported(OP, "no exact circular projective basis"));
    }
    let (x, r0) = signed_axis(exact_add(m.pos, -c.pos, OP)?)?;
    let (y, s0) = signed_axis(exact_add(m.pos, -a.pos, OP)?)?;
    let (xx, r1) = signed_axis(exact_add(n.pos, -d.pos, OP)?)?;
    let (yy, s1) = signed_axis(exact_add(n.pos, -b.pos, OP)?)?;
    let (axis, length) = signed_axis(exact_add(n.pos, -m.pos, OP)?)?;
    if x != xx || y != yy || r0 != s0 || r1 != s1 || r0 == r1 || x.cross(y) != axis {
        return Err(unsupported(
            OP,
            "net is not an oriented affine circular radius law",
        ));
    }
    Ok(SectionNet {
        corners: [a.pos, c.pos, d.pos, b.pos],
        sharp: [m.pos, n.pos],
        x,
        y,
        axis,
        radii: [r0, r1],
        length,
    })
}

fn face_ids(b: &BrepBodyV2, f: &Face) -> R<Vec<CoedgeId>> {
    let [outer] = f.outer_loop.as_slice() else {
        return Err(unsupported(OP, "face has no outer trim"));
    };
    let l = b
        .loops
        .iter()
        .find(|l| l.id == *outer)
        .ok_or_else(|| unsupported(OP, "face outer trim is absent"))?;
    if !f.inner_loops.is_empty() {
        return Err(unsupported(
            OP,
            "inner loop is outside closed section profile",
        ));
    }
    Ok(l.coedges.clone())
}
fn eq_vertices(b: &BrepBodyV2, e: &Edge) -> R<[Vec3; 2]> {
    let v = |id: &VertexId| {
        b.vertices
            .iter()
            .find(|v| v.id == *id)
            .map(|v| v.position)
            .ok_or_else(|| unsupported(OP, "missing edge endpoint"))
    };
    Ok([v(&e.start)?, v(&e.end)?])
}
fn directed(points: [Vec3; 2], dir: Orientation) -> [Vec3; 2] {
    if dir == Orientation::Forward {
        points
    } else {
        [points[1], points[0]]
    }
}
fn paired_owner<'a>(b: &'a BrepBodyV2, f: &Face, c: &Coedge) -> R<(&'a Face, &'a Coedge)> {
    let t = c
        .twin
        .as_ref()
        .and_then(|id| b.coedges.iter().find(|q| q.id == *id))
        .ok_or_else(|| unsupported(OP, "open cut or unpaired tangent use"))?;
    if t.twin.as_ref() != Some(&c.id) || t.edge != c.edge || t.orientation == c.orientation {
        return Err(unsupported(OP, "nonreciprocal tangent use"));
    }
    let mut owners = b
        .faces
        .iter()
        .filter(|face| face_ids(b, face).is_ok_and(|r| r.contains(&t.id)));
    let owner = owners
        .next()
        .ok_or_else(|| unsupported(OP, "no actual neighboring face"))?;
    if owners.next().is_some() || owner.id == f.id {
        return Err(unsupported(OP, "ambiguous tangent owner"));
    }
    Ok((owner, t))
}
fn exactly_planar_uv(frame: &Plane, p: Vec3) -> R<[f64; 2]> {
    let xy = [cardinal(frame.x_axis), cardinal(frame.y_axis)];
    let [Some((i, si)), Some((j, sj))] = xy else {
        return Err(unsupported(
            OP,
            "adjacent trim chart axes must be exact signed cardinals",
        ));
    };
    let d = xyz(exact_add(p, -frame.origin, OP)?);
    let uv = [si * d[i], sj * d[j]];
    if exact_add(
        exact_add(frame.origin, frame.x_axis * uv[0], OP)?,
        frame.y_axis * uv[1],
        OP,
    )? != p
    {
        return Err(unsupported(
            OP,
            "actual coedge master does not lie on its finite trim chart",
        ));
    }
    Ok(uv)
}
fn expected_plane_trim(b: &BrepBodyV2, e: &Edge, dir: Orientation, frame: &Plane) -> R<PCurve2D> {
    let uv = |p: Vec3| exactly_planar_uv(frame, p);
    match &e.curve {
        Curve3D::Line { start, end } => {
            if [*start, *end] != eq_vertices(b, e)? || e.domain != UNIT_SECTION {
                return Err(unsupported(
                    OP,
                    "tangent rail master or domain disagrees with its vertices",
                ));
            }
            let [p, q] = directed([*start, *end], dir);
            Ok(PCurve2D::Line {
                start: uv(p)?,
                end: uv(q)?,
                domain: UNIT_SECTION,
            })
        }
        Curve3D::NurbsCurve { curve }
            if curve.degree == 2
                && curve.knots == [0., 0., 0., 1., 1., 1.]
                && e.domain == UNIT_SECTION =>
        {
            let mut controls = curve
                .control_points
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: uv(p.pos)?,
                        weight: p.weight,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            if dir == Orientation::Reversed {
                controls.reverse();
            }
            Ok(PCurve2D::NurbsCurve {
                degree: 2,
                knots: curve.knots.clone(),
                control_points: controls,
                domain: UNIT_SECTION,
            })
        }
        _ => Err(unsupported(
            OP,
            "uncertified shared trim on varying section",
        )),
    }
}
fn uv_line(p: [f64; 2], q: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: p,
        end: q,
        domain: UNIT_SECTION,
    }
}

fn skin_copy(b: &BrepBodyV2, f: &Face, ids: &[CoedgeId]) -> R<BrepBodyV2> {
    let mut s = b.clone();
    s.faces.retain(|q| q.id == f.id);
    s.shells[0].kind = ShellKind::Open;
    s.shells[0].faces = vec![f.id.clone()];
    s.loops.retain(|q| f.outer_loop.as_ref() == Some(&q.id));
    s.coedges.retain(|q| ids.contains(&q.id));
    for c in &mut s.coedges {
        c.twin = None;
    }
    s.edges.retain(|e| s.coedges.iter().any(|c| c.edge == e.id));
    s.vertices
        .retain(|v| s.edges.iter().any(|e| e.start == v.id || e.end == v.id));
    Ok(s)
}

fn incidence(
    b: &BrepBodyV2,
    f: &Face,
    ids: &[CoedgeId],
    net: &SectionNet,
) -> R<Vec<(usize, FaceId, CoedgeId)>> {
    let mut owner_roles = Vec::new();
    for cid in ids {
        let c = b
            .coedges
            .iter()
            .find(|c| c.id == *cid)
            .ok_or_else(|| unsupported(OP, "missing section coedge"))?;
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return Err(unsupported(
                OP,
                "natural section use is not linear in its chart",
            ));
        };
        let i = (0..4)
            .find(|&i| start == PATCH_CORNERS[i] && end == PATCH_CORNERS[(i + 1) % 4])
            .ok_or_else(|| unsupported(OP, "invalid actual natural trim traversal"))?;
        if domain != UNIT_SECTION {
            return Err(unsupported(OP, "invalid natural trim interval"));
        }
        let e = b
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| unsupported(OP, "missing natural interval master"))?;
        if directed(eq_vertices(b, e)?, c.orientation) != [net.corners[i], net.corners[(i + 1) % 4]]
        {
            return Err(unsupported(OP, "vertex and natural trim endpoint mismatch"));
        }
        let (owner, t) = paired_owner(b, f, c)?;
        let actual = normal(owner)?;
        let expected = [-net.axis, net.y, net.axis, net.x][i];
        if actual != expected {
            return Err(unsupported(
                OP,
                "incidence disagrees with axial caps or tangent normals",
            ));
        }
        let Surface3D::Plane { frame } = owner.surface else {
            return Err(unsupported(OP, "nonplanar neighboring owner"));
        };
        if t.pcurve != expected_plane_trim(b, e, t.orientation, &frame)? {
            return Err(unsupported(
                OP,
                "actual shared trim differs from exact full model edge chart",
            ));
        }
        owner_roles.push((i, owner.id.clone(), t.id.clone()));
    }
    if owner_roles
        .iter()
        .map(|(_, f, _)| f)
        .collect::<BTreeSet<_>>()
        .len()
        != 4
    {
        return Err(unsupported(
            OP,
            "four distinct axial and tangent neighbors are required",
        ));
    }
    Ok(owner_roles)
}

fn surrogate(
    b: &BrepBodyV2,
    f: &Face,
    ids: &[CoedgeId],
    net: &SectionNet,
    t: f64,
) -> R<BrepBodyV2> {
    let mut check = b.clone();
    // The ruled family has affine radius; all four transition contacts are
    // on the exact plane of its chords. This plane is solely a closure
    // proof chart. The returned editable B-Rep keeps every rational curve.
    let [a, c, d, e] = net.corners;
    let u = c - a;
    let v = e - a;
    let n = u.cross(v).normalize();
    let x = u.normalize();
    let frame = Plane {
        origin: a,
        x_axis: x,
        y_axis: n.cross(x),
        normal: n,
    };
    RigidPlacement::try_from(frame)?;
    let uv = |p: Vec3| {
        let diff = p - frame.origin;
        let q = [diff.dot(frame.x_axis), diff.dot(frame.y_axis)];
        if (frame.origin + frame.x_axis * q[0] + frame.y_axis * q[1]).distance(p) > t * 0.125 {
            Err(unsupported(
                OP,
                "chord support topology could not be certified within tolerance",
            ))
        } else {
            Ok(q)
        }
    };
    let mut coords = [[0.; 2]; 4];
    for (i, p) in [a, c, d, e].into_iter().enumerate() {
        coords[i] = uv(p)?;
    }
    let fr = check
        .faces
        .iter_mut()
        .find(|q| q.id == f.id)
        .ok_or_else(|| unsupported(OP, "missing section proxy face"))?;
    fr.surface = Surface3D::Plane { frame };
    fr.domain = SurfaceDomain {
        u: ParameterRange {
            min: coords.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
            max: coords
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max),
        },
        v: ParameterRange {
            min: coords.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
            max: coords
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max),
        },
    };
    for cid in ids {
        let ci = check
            .coedges
            .iter()
            .position(|q| q.id == *cid)
            .ok_or_else(|| unsupported(OP, "missing proxy use"))?;
        let PCurve2D::Line { start, end, .. } = check.coedges[ci].pcurve else {
            return Err(unsupported(OP, "invalid proxy use"));
        };
        let index = |u| {
            PATCH_CORNERS
                .iter()
                .position(|p| *p == u)
                .ok_or_else(|| unsupported(OP, "missing proxy corner"))
        };
        check.coedges[ci].pcurve = uv_line(coords[index(start)?], coords[index(end)?]);
        let e = check
            .edges
            .iter()
            .position(|e| e.id == check.coedges[ci].edge)
            .ok_or_else(|| unsupported(OP, "missing proxy master"))?;
        if !matches!(check.edges[e].curve, Curve3D::NurbsCurve { .. }) {
            continue;
        }
        let [p, q] = eq_vertices(&check, &check.edges[e])?;
        check.edges[e].curve = Curve3D::Line { start: p, end: q };
        check.edges[e].domain = UNIT_SECTION;
        let twin = check.coedges[ci]
            .twin
            .clone()
            .ok_or_else(|| unsupported(OP, "missing proxy twin"))?;
        let owner = b
            .faces
            .iter()
            .find(|f| face_ids(b, f).is_ok_and(|r| r.contains(&twin)))
            .ok_or_else(|| unsupported(OP, "missing proxy twin owner"))?;
        let Surface3D::Plane { frame } = owner.surface else {
            return Err(unsupported(OP, "nonplanar axial proxy cap"));
        };
        let ti = check
            .coedges
            .iter()
            .position(|q| q.id == twin)
            .ok_or_else(|| unsupported(OP, "missing cap proxy trim"))?;
        check.coedges[ti].pcurve = expected_plane_trim(
            &check,
            &check.edges[e],
            check.coedges[ti].orientation,
            &frame,
        )?;
    }
    Ok(check)
}

/// Measure data reconstructed from the verified rational net and its owned
/// planar neighbors. The chord proxy is never emitted as geometry.
pub(in crate::brep::v2) struct ClosedVariableSection {
    pub chord: BrepBodyV2,
    pub curved_face: FaceId,
    pub sharp: [Vec3; 2],
    pub axes: [Vec3; 3],
    pub radii: [f64; 2],
    pub length: f64,
}

/// Recognize only our strict circular section basis amongst all closed
/// rational models; neighboring validator domains are untouched.
pub(in crate::brep::v2) fn closed_section_proof(
    b: &BrepBodyV2,
    t: f64,
) -> Option<R<ClosedVariableSection>> {
    if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
        return None;
    }
    let mut candidates = b.faces.iter().filter(|f| {
        matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if
        (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,1,3,2)&&
        s.control_points.iter().map(|p|p.weight).eq([1.,1.,1.,1.,2.,2.]))
    });
    let f = candidates.next()?;
    Some((|| {
        range_check(t)?;
        if candidates.next().is_some() || b.faces.len() > 65 || b.vertices.len() > 132 {
            return Err(unsupported(
                OP,
                "closed section certificate accepts one bounded fillet face",
            ));
        }
        let net = section_net(f)?;
        let ids = face_ids(b, f)?;
        if ids.len() != 4 {
            return Err(unsupported(OP, "four natural boundary uses are required"));
        }
        let roles = incidence(b, f, &ids, &net)?;
        // Check every corner and its sharp control against all untouched
        // supports. The positive-weight convex hull proves complete clearance
        // except precisely on the four owned neighboring charts.
        for g in b.faces.iter().filter(|g| g.id != f.id) {
            let _ = normal(g)?;
            for v in &b.vertices {
                if support_cmp(g, v.position, 0.)? == Ordering::Greater {
                    return Err(unsupported(
                        OP,
                        "closed shell vertices escape an exact support halfspace",
                    ));
                }
            }
            let role = roles.iter().find(|(_, id, _)| *id == g.id).map(|a| a.0);
            for (j, point) in net.corners.into_iter().chain(net.sharp).enumerate() {
                let cap_contact = matches!((role, j), (Some(0), 0 | 1 | 4) | (Some(2), 2 | 3 | 5));
                let q = support_cmp(g, point, if role.is_none() { -t } else { 0. })?;
                if (cap_contact && q != Ordering::Equal)
                    || (!cap_contact && role.is_some() && q == Ordering::Greater)
                    || (role.is_none() && q != Ordering::Less)
                {
                    return Err(unsupported(
                        OP,
                        "fillet control hull lacks separation on an actual support",
                    ));
                }
            }
        }
        // Each verified section curve sits between its chord and the sharp
        // point with no axis reversals. The surrogate proves the residual
        // shell has positive volume and correct reciprocal topology. The
        // actual skin (not the proxy) is independently verified.
        validate::validate(&skin_copy(b, f, &ids)?, t)?;
        let chord = surrogate(b, f, &ids, &net, t)?;
        validate::validate(&chord, t)?;
        Ok(ClosedVariableSection {
            chord,
            curved_face: f.id.clone(),
            sharp: net.sharp,
            axes: [net.x, net.y, net.axis],
            radii: net.radii,
            length: net.length,
        })
    })())
}

pub(crate) fn certified_closed_variable_fillet(b: &BrepBodyV2, t: f64) -> Option<R<()>> {
    closed_section_proof(b, t).map(|proof| proof.map(|_| ()))
}

/// Obtain scaffold vertex identities from the reciprocal cap/side topology.
/// The plane-cut scaffold rounds its intersections, but none of those
/// coordinates are carried into the authored circular section.
fn scaffold_corners(
    b: &BrepBodyV2,
    face: &Face,
    ids: &[CoedgeId],
    net: &SectionNet,
    old: [Vec3; 4],
    tolerance: f64,
) -> R<[VertexId; 4]> {
    let mut rails: [Option<[VertexId; 2]>; 4] = Default::default();
    for id in ids {
        let c = b
            .coedges
            .iter()
            .find(|c| c.id == *id)
            .ok_or_else(|| unsupported(OP, "missing scaffold use"))?;
        let (owner, _) = paired_owner(b, face, c)?;
        let n = normal(owner)?;
        let i = [-net.axis, net.y, net.axis, net.x]
            .iter()
            .position(|p| *p == n)
            .ok_or_else(|| unsupported(OP, "scaffold lacks axial cap or tangent side"))?;
        let e = b
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| unsupported(OP, "missing scaffold edge"))?;
        let mut points = eq_vertices(b, e)?;
        let mut endpoints = [e.start.clone(), e.end.clone()];
        if c.orientation == Orientation::Reversed {
            endpoints.reverse();
            points.reverse();
        }
        if points[0].distance(old[i]) > tolerance
            || points[1].distance(old[(i + 1) % 4]) > tolerance
            || rails[i].replace(endpoints).is_some()
        {
            return Err(unsupported(
                OP,
                "scaffold incidence disagrees with tangent contacts",
            ));
        }
    }
    let [Some([a, b]), Some([cb, c]), Some([cc, d]), Some([cd, ca])] = rails else {
        return Err(unsupported(
            OP,
            "four axial and tangent scaffold rails are required",
        ));
    };
    if (a != ca || b != cb || c != cc || d != cd)
        || [&a, &b, &c, &d].into_iter().collect::<BTreeSet<_>>().len() != 4
    {
        return Err(unsupported(
            OP,
            "scaffold contacts do not close a four-corner ring",
        ));
    }
    Ok([a, b, c, d])
}

/// Replace a certified closed convex host edge with its exact affine-radius
/// normal-section blend. The one constant chamfer supplies only incidence
/// and names. Its bevel is never retained, emitted, or used as geometry.
pub fn variable_section_fillet_edge(
    host: &BrepBodyV2,
    target: &EdgeId,
    law: SectionRadiusLawV2,
    new_face: FaceId,
    tolerance: f64,
) -> R<crate::brep::v2::edit::EditedBody> {
    use std::collections::{BTreeMap, BTreeSet};
    let temporary = BodyId(format!("{}:section-radius-proof", host.id.0));
    let skin = variable_section_fillet_skin(host, target, law, temporary, tolerance)?.skin;
    let preview = &skin.faces[0];
    let net = section_net(preview)?;
    // The smaller cut contains both final trims inside the planar support domains.
    let scaffold_radius = law.start_radius.min(law.end_radius);
    let olda = section(net.sharp[0], scaffold_radius, net.x, net.y)?;
    let oldb = section(net.sharp[1], scaffold_radius, net.x, net.y)?;
    let old = [
        olda.control_points[0].pos,
        olda.control_points[2].pos,
        oldb.control_points[2].pos,
        oldb.control_points[0].pos,
    ];

    let mut out = super::edge_chamfer::chamfer_edge(
        host,
        target,
        scaffold_radius,
        new_face.clone(),
        tolerance,
    )?;
    let b = &mut out.body;
    let fi = b
        .faces
        .iter()
        .position(|f| f.id == new_face)
        .ok_or_else(|| unsupported(OP, "missing scaffold face"))?;
    let shape_ids = face_ids(b, &b.faces[fi])?;
    if shape_ids.len() != 4 {
        return Err(unsupported(
            OP,
            "normal cuts require a four-sided owned incidence",
        ));
    }
    let local_ids = scaffold_corners(b, &b.faces[fi], &shape_ids, &net, old, tolerance)?;
    for v in &mut b.vertices {
        if let Some(i) = local_ids.iter().position(|id| *id == v.id) {
            v.position = net.corners[i];
        }
    }
    let positions = b
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect::<BTreeMap<_, _>>();
    let mut modified = BTreeSet::new();
    for e in &mut b.edges {
        if !local_ids.contains(&e.start) && !local_ids.contains(&e.end) {
            continue;
        }
        let (p, q) = (positions[&e.start], positions[&e.end]);
        if !matches!(e.curve, Curve3D::Line { .. }) || e.domain != UNIT_SECTION {
            return Err(unsupported(
                OP,
                "scaffold edge is not a canonical straight master",
            ));
        }
        e.curve = Curve3D::Line { start: p, end: q };
        modified.insert(e.id.clone());
    }
    for cid in &shape_ids {
        let ci = b
            .coedges
            .iter()
            .position(|c| c.id == *cid)
            .ok_or_else(|| unsupported(OP, "scaffold use disappeared"))?;
        let ei = b
            .edges
            .iter()
            .position(|e| e.id == b.coedges[ci].edge)
            .ok_or_else(|| unsupported(OP, "missing scaffold master"))?;
        let [p, q] = eq_vertices(b, &b.edges[ei])?;
        let [u, v] = directed([p, q], b.coedges[ci].orientation);
        let j = (0..4)
            .find(|&j| u == net.corners[j] && v == net.corners[(j + 1) % 4])
            .ok_or_else(|| unsupported(OP, "scaffold ring has incompatible direction or roles"))?;
        b.coedges[ci].pcurve = uv_line(PATCH_CORNERS[j], PATCH_CORNERS[(j + 1) % 4]);
        if j != 0 && j != 2 {
            continue;
        }
        let (master, reverse) = skin
            .edges
            .iter()
            .find_map(|e| {
                let Curve3D::NurbsCurve { curve } = &e.curve else {
                    return None;
                };
                let a = curve.control_points.first()?.pos;
                let z = curve.control_points.last()?.pos;
                if a == p && z == q {
                    Some((curve, false))
                } else if a == q && z == p {
                    Some((curve, true))
                } else {
                    None
                }
            })
            .ok_or_else(|| unsupported(OP, "no true circular station matches scaffold edge"))?;
        let mut curve = master.clone();
        if reverse {
            curve.control_points.reverse();
        }
        b.edges[ei].curve = Curve3D::NurbsCurve { curve };
    }
    b.faces[fi].surface = preview.surface.clone();
    b.faces[fi].domain = preview.domain;
    b.faces[fi].orientation = preview.orientation;
    for g in 0..b.faces.len() {
        if g == fi {
            continue;
        }
        let f = &b.faces[g];
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported(OP, "nonplanar closed support"));
        };
        for cid in face_ids(b, f)? {
            let ci = b
                .coedges
                .iter()
                .position(|c| c.id == cid)
                .ok_or_else(|| unsupported(OP, "missing planar coedge"))?;
            if !modified.contains(&b.coedges[ci].edge) {
                continue;
            }
            let e = b
                .edges
                .iter()
                .find(|e| e.id == b.coedges[ci].edge)
                .ok_or_else(|| unsupported(OP, "missing planar master"))?;
            b.coedges[ci].pcurve = expected_plane_trim(b, e, b.coedges[ci].orientation, &frame)?;
        }
    }
    certified_closed_variable_fillet(b, tolerance)
        .ok_or_else(|| unsupported(OP, "closed varying section candidate was not recognized"))??;
    out.evolution = super::edge_chamfer::lineage(host, b);
    Ok(out)
}

/// Return None for unrelated solids; reject recognized but invalid blends.
pub(crate) fn certified_section_moments(
    body: &BrepBodyV2,
    tolerance: f64,
) -> Option<R<crate::brep::v2::measure::SolidMoments>> {
    Some(closed_section_proof(body, tolerance)?.and_then(|proof| {
        let mut local = proof.local_moments(tolerance)?;
        local.centroid = body.placement.world_point(local.centroid)?;
        Ok(local)
    }))
}

impl ClosedVariableSection {
    /// Restore the analytic volume and first moments missing in the chord proxy.
    pub(in crate::brep::v2) fn local_moments(
        &self,
        tolerance: f64,
    ) -> R<crate::brep::v2::measure::SolidMoments> {
        let mut chord = self.chord.clone();
        chord.placement = RigidPlacement::try_from(Plane::xy())?;
        let reference = crate::brep::v2::measure::measure_with_tolerance(&chord, tolerance)?;
        let [a, b] = self.radii;
        let [x, y, axis] = self.axes;
        let length = self.length;
        // At each station the restored lens is quarter disk minus the right
        // triangle. Its area is (π/4−1/2)r², and each inward first moment is
        // (π/4−2/3)r³ about the original sharp corner. Integrate a positive
        // Bernstein form of r², v*r² and r³ over the unit rail interval.
        let c_area = std::f64::consts::FRAC_PI_4 - 0.5;
        let c_moment = std::f64::consts::FRAC_PI_4 - 2. / 3.;
        let ab = a * b;
        let mean2 = (a * a + ab + b * b) / 3.;
        let mean3 = (a * a + b * b) * (a + b) / 4.;
        let vmean2 = (a * a + 2. * ab + 3. * b * b) / 12.;
        let restored = length * c_area * mean2;
        let axial = length * length * c_area * vmean2;
        let lateral = length * c_moment * mean3;
        let volume = reference.volume + restored;
        let centroid = reference.centroid
            + ((self.sharp[0] - reference.centroid) * restored + axis * axial - (x + y) * lateral)
                * (1. / volume);
        if !(restored.is_finite()
            && restored > 0.
            && volume.is_finite()
            && volume > 0.
            && xyz(centroid).iter().all(|p| p.is_finite()))
        {
            return Err(precision(OP));
        }
        Ok(crate::brep::v2::measure::SolidMoments { volume, centroid })
    }
}
