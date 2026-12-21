//! Right-quarter sector proof and moments.
use super::*;

/// Nominal quarter-circle certification uses an exact, stored f64 control
/// equivalence, not a distance fit. In each radial plane, write coordinates
/// relative to O as P0=R e0, P1=R(e0+e1), P2=R e1 with orthogonal unit
/// signed coordinate axes. With B_i the quadratic Bernstein polynomials,
/// homogeneous control weights (1, sqrt(1/2), 1) give
/// Nx²+Ny²=R²D² identically: set a=1-t, b=t, then
/// Nx/R=a²+sqrt(2)ab, Ny/R=b²+sqrt(2)ab and
/// D=a²+sqrt(2)ab+b². Axial weights repeat, so the net is a straight
/// orthogonal translation of that entire circle segment, not a loft fit.
///
/// sqrt(1/2) is irrational. Require exactly the canonical rounded constant;
/// do not accept any nearby coefficient via geometric tolerance. To bound
/// encoding error, let C=(B0 P0+w B1 P1+B2 P2)/D. Then
/// dC/dw=B1[B0(P1-P0)+B2(P1-P2)]/D². On the weight rounding interval
/// D>=1/2, |dC/dw|<=2R and |d²C/(dt dw)|<=28R. Thus the true stored
/// radius (a monotone polar arc) differs by at most 2R*|delta w| at any
/// angle, and curved length by at most 28R*|delta w|, where |delta w|
/// <=2^-54. Sector area and radial moment follow the squared/cubed
/// radial bounds. This is a roundoff-scale representation error, not
/// a claimed real-arithmetic identity for a dyadic approximation to sqrt(1/2).
pub(super) struct RightQuarterSector {
    center: Vec3,
    e0: Vec3,
    e1: Vec3,
    axial: Vec3,
    radius: f64,
    height: f64,
}

impl RightQuarterSector {
    pub(super) fn properties(&self, b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
        let Self {
            center,
            e0,
            e1,
            axial,
            radius: r,
            height: h,
        } = *self;
        let o = b.placement.world_vector(center)?;
        let x = b.placement.world_vector(e0)?;
        let y = b.placement.world_vector(e1)?;
        let d = b.placement.world_vector(axial)?;
        let max = |a: f64, c: f64| {
            if a >= 0. && c >= 0. {
                r * a.hypot(c)
            } else {
                r * a.max(c).max(0.)
            }
        };
        let lower = Vec3::new(-max(-x.x, -y.x), -max(-x.y, -y.y), -max(-x.z, -y.z));
        let upper = Vec3::new(max(x.x, y.x), max(x.y, y.y), max(x.z, y.z));
        let dlo = Vec3::new(d.x.min(0.), d.y.min(0.), d.z.min(0.));
        let dhi = Vec3::new(d.x.max(0.), d.y.max(0.), d.z.max(0.));
        let cap = (PI / 4.) * r * r;
        let budget = r.min(h).mul_add(1e-6, 0.).min(1e-6);
        checked(
            2. * cap + h * r * (2. + FRAC_PI_2),
            cap * h,
            placed(o, (x + y) * (r * (4. / (3. * PI))) + d * 0.5, budget)?,
            placed(o, lower + dlo, budget)?,
            placed(o, upper + dhi, budget)?,
        )
    }
}

/// Only used after the shared manifold and orientation validator has
/// succeeded. This narrower certificate requires exact correspondence
/// across every cap/wall, despite the validator's usual fit tolerance.
pub(super) fn right_quarter_sector(b: &BrepBodyV2) -> Option<RightQuarterSector> {
    use std::f64::consts::FRAC_1_SQRT_2 as W;
    if (
        b.shells.len(),
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
    ) != (1, 5, 9, 6)
        || b.shells[0].kind != ShellKind::Outer
    {
        return None;
    }
    let f = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))?;
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return None;
    };
    let clamped = |p: ParameterRange| [p.min, p.min, p.min, p.max, p.max, p.max];
    let (u, v) = (f.domain.u, f.domain.v);
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (2, 1, 3, 2)
        || s.knots_u.as_slice() != clamped(u)
        || s.knots_v.as_slice() != [v.min, v.min, v.max, v.max]
        || !s
            .control_points
            .iter()
            .map(|p| p.weight)
            .eq([1., 1., W, W, 1., 1.])
        || full_tensor_face(b, f, s, "measure").is_err()
    {
        return None;
    }
    let cp: [Vec3; 6] = std::array::from_fn(|i| s.control_points[i].pos);
    let (i, di) = axis_difference(cp[2], cp[0])?;
    let (j, dj) = axis_difference(cp[2], cp[4])?;
    let (k, dk) = axis_difference(cp[1], cp[0])?;
    let r = di.abs();
    let h = dk.abs();
    if i == j || i == k || j == k || dj.abs() != r || !r.is_normal() || !h.is_normal() {
        return None;
    }
    for row in [2, 4] {
        if axis_difference(cp[row + 1], cp[row]) != Some((k, dk)) {
            return None;
        }
    }
    // cp0=P0, cp2=tangent, cp4=P2. Choose the missing corner's
    // coordinates directly, avoiding a rounded inferred center.
    let mut c = vec_components(cp[0]);
    c[j] = vec_components(cp[4])[j];
    let center = Vec3::new(c[0], c[1], c[2]);
    c[k] = vec_components(cp[1])[k];
    let top = Vec3::new(c[0], c[1], c[2]);
    let corners = [center, cp[0], cp[4], top, cp[1], cp[5]];
    let vertex = |id: &VertexId| {
        let p = b.vertices.iter().find(|p| &p.id == id)?.position;
        corners.iter().position(|q| *q == p)
    };
    // Expected edge indices: four radii, three generators, two arcs.
    let edges = [
        [0, 1],
        [0, 2],
        [3, 4],
        [3, 5],
        [0, 3],
        [1, 4],
        [2, 5],
        [1, 2],
        [4, 5],
    ];
    let mut by_kind = [None; 9];
    for e in &b.edges {
        let [a, z] = [vertex(&e.start)?, vertex(&e.end)?];
        let kind = edges
            .iter()
            .position(|pair| *pair == [a, z] || *pair == [z, a])?;
        if by_kind[kind].replace(e).is_some() {
            return None;
        }
        match (&e.curve, kind) {
            (Curve3D::Line { start, end }, 0..=6)
                if *start == corners[a]
                    && *end == corners[z]
                    && e.domain.min == 0.
                    && e.domain.max == 1. => {}
            (Curve3D::NurbsCurve { curve }, 7..=8) => {
                let tangent = cp[2 + (kind - 7)];
                if curve.closed
                    || curve.degree != 2
                    || curve.knots.as_slice() != clamped(e.domain)
                    || !curve.control_points.iter().map(|p| (p.pos, p.weight)).eq([
                        (corners[a], 1.),
                        (tangent, W),
                        (corners[z], 1.),
                    ])
                {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let face_edges = [
        [5, 6, 7, 8].as_slice(),
        &[0, 1, 7],
        &[2, 3, 8],
        &[0, 2, 4, 5],
        &[1, 3, 4, 6],
    ];
    let mut face_seen = [false; 5];
    for face in &b.faces {
        let ring = b
            .loops
            .iter()
            .find(|r| Some(&r.id) == face.outer_loop.as_ref())?;
        if !face.inner_loops.is_empty() || ring.coedges.len() > 4 {
            return None;
        }
        let mut actual = Vec::with_capacity(4);
        for id in &ring.coedges {
            let co = b.coedges.iter().find(|co| &co.id == id)?;
            let kind = by_kind
                .iter()
                .position(|e| e.is_some_and(|e| e.id == co.edge))?;
            let e = by_kind[kind]?;
            if face.id != f.id {
                let Surface3D::Plane { frame } = face.surface else {
                    return None;
                };
                if !planar_sector_lift(frame, co, e) {
                    return None;
                }
            }
            actual.push(kind);
        }
        actual.sort_unstable();
        let kind = face_edges.iter().position(|x| *x == actual.as_slice())?;
        if (kind == 0) != (face.id == f.id) || face_seen[kind] {
            return None;
        }
        face_seen[kind] = true;
    }
    let axis = |i, v| {
        let mut a = [0.; 3];
        a[i] = v;
        Vec3::new(a[0], a[1], a[2])
    };
    Some(RightQuarterSector {
        center,
        e0: axis(j, dj.signum()),
        e1: axis(i, di.signum()),
        axial: axis(k, dk),
        radius: r,
        height: h,
    })
}

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let lost = if a.abs() >= b.abs() {
        (s - a) - b
    } else {
        (s - b) - a
    };
    (s.is_finite() && lost == 0.).then_some(s)
}
fn axis_difference(a: Vec3, b: Vec3) -> Option<(usize, f64)> {
    let mut diff = None;
    for (i, (a, b)) in vec_components(a)
        .into_iter()
        .zip(vec_components(b))
        .enumerate()
    {
        if a != b && diff.replace((i, exact_sum(a, -b)?)).is_some() {
            return None;
        }
    }
    diff
}

fn planar_sector_lift(fr: Plane, co: &Coedge, e: &Edge) -> bool {
    let basis = |v: Vec3| {
        let (j, s) = axis_difference(v, Vec3::zero())?;
        (s.abs() == 1.).then_some((j, s))
    };
    let (Some((j, s)), Some((k, t))) = (basis(fr.x_axis), basis(fr.y_axis)) else {
        return false;
    };
    if j == k {
        return false;
    }
    let lift = |p: [f64; 2]| {
        let mut q = vec_components(fr.origin);
        q[j] = exact_sum(q[j], s * p[0])?;
        q[k] = exact_sum(q[k], t * p[1])?;
        Some(Vec3::new(q[0], q[1], q[2]))
    };
    let forward = co.orientation == Orientation::Forward;
    match (&co.pcurve, &e.curve) {
        (PCurve2D::Line { start, end, .. }, Curve3D::Line { start: p, end: q }) => {
            [lift(*start), lift(*end)]
                == if forward {
                    [Some(*p), Some(*q)]
                } else {
                    [Some(*q), Some(*p)]
                }
        }
        (
            PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            },
            Curve3D::NurbsCurve { curve },
        ) => {
            *degree == 2
                && knots.as_slice()
                    == [
                        domain.min, domain.min, domain.min, domain.max, domain.max, domain.max,
                    ]
                && control_points.len() == 3
                && control_points.iter().enumerate().all(|(i, p)| {
                    let c = &curve.control_points[if forward { i } else { 2 - i }];
                    lift(p.position) == Some(c.pos) && p.weight == c.weight
                })
        }
        _ => false,
    }
}

