//! Exact materialization of a certified NURBS/finite-plane section. This
//! partitions two sheets; it never promotes an open face to a solid.
use super::super::*;
use super::mixed_ssi::{intersect_nurbs_plane, intersect_nurbs_plane_for_split, IsoAxis, MixedPlaneSection, PlaneSeamDirection};
use crate::NurbsSurface;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];
const OP: &str = "boolean.mixed_trim";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn add(a: f64, b: f64) -> Option<f64> {
    let (big, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let s = a + b;
    (s.is_finite() && small - (s - big) == 0.).then_some(s)
}
fn mul(a: f64, b: f64) -> Option<f64> {
    let r = a * b;
    if a == 0. || b == 0. || a.abs() == 1. || b.abs() == 1. {
        return r.is_finite().then_some(r);
    }
    (r.is_finite()
        && r.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -r) == 0.)
        .then_some(r)
}
fn lift(frame: Plane, [u, v]: Uv) -> R<Vec3> {
    let [o, x, y] = [frame.origin, frame.x_axis, frame.y_axis].map(xyz);
    let at = |i: usize| {
        let exact = || add(add(o[i], mul(x[i], u)?)?, mul(y[i], v)?);
        exact().ok_or_else(|| unsupported("plane trim control is not exactly representable"))
    };
    Ok(Vec3::new(at(0)?, at(1)?, at(2)?))
}
fn corners(domain: SurfaceDomain) -> [Uv; 4] {
    let (u, v) = (domain.u, domain.v);
    [
        [u.min, v.min],
        [u.max, v.min],
        [u.max, v.max],
        [u.min, v.max],
    ]
}
fn ends(pc: &PCurve2D) -> Option<(Uv, Uv)> {
    match pc {
        PCurve2D::Line { start, end, .. } => Some((*start, *end)),
        PCurve2D::NurbsCurve { control_points, .. } => Some((
            control_points.first()?.position,
            control_points.last()?.position,
        )),
        _ => None,
    }
}
fn handle(body: &BodyId, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: body.clone(),
        entity,
    }
}
fn one<T>(table: &[T], by: impl Fn(&T) -> bool) -> R<&T> {
    let mut matches = table.iter().filter(|item| by(item));
    match (matches.next(), matches.next()) {
        (Some(item), None) => Ok(item),
        _ => Err(unsupported("missing or ambiguous topology reference")),
    }
}
fn edge<'a>(b: &'a BrepBodyV2, c: &Coedge) -> R<&'a Edge> {
    one(&b.edges, |e| e.id == c.edge)
}
fn vertices<'a>(b: &'a BrepBodyV2, e: &Edge) -> R<[&'a Vertex; 2]> {
    Ok([
        one(&b.vertices, |v| v.id == e.start)?,
        one(&b.vertices, |v| v.id == e.end)?,
    ])
}

struct Quad<'a> {
    face: &'a Face,
    shell: &'a Shell,
    ring: &'a Loop,
    uses: [&'a Coedge; 4],
}
fn quad<'a>(body: &'a BrepBodyV2, id: &FaceId) -> R<Quad<'a>> {
    let ([shell], [face], [ring]) = (
        body.shells.as_slice(),
        body.faces.as_slice(),
        body.loops.as_slice(),
    ) else {
        return Err(unsupported("requires one isolated open quadrilateral face"));
    };
    if body.id.0.trim().is_empty()
        || &face.id != id
        || shell.kind != ShellKind::Open
        || shell.faces.as_slice() != [face.id.clone()]
        || face.orientation != Orientation::Forward
        || !face.inner_loops.is_empty()
        || face.outer_loop.as_ref() != Some(&ring.id)
        || body.vertices.len() != 4
        || body.edges.len() != 4
        || body.coedges.len() != 4
    {
        return Err(unsupported(
            "requires a forward single open four-edge loop without holes",
        ));
    }
    let [a, b, c, d] = ring.coedges.as_slice() else {
        return Err(unsupported("expected four directed coedges"));
    };
    let co = |i: &CoedgeId| one(&body.coedges, |c| &c.id == i);
    let uses = [co(a)?, co(b)?, co(c)?, co(d)?];
    if uses.iter().any(|c| c.twin.is_some())
        || uses.iter().map(|c| &c.id).collect::<BTreeSet<_>>().len() != 4
    {
        return Err(unsupported("expected four independent open boundary uses"));
    }
    Ok(Quad {
        face,
        shell,
        ring,
        uses,
    })
}
fn natural<'a>(q: &Quad<'a>) -> R<[&'a Coedge; 4]> {
    let uv = corners(q.face.domain);
    let slot = |i: usize| {
        one(&q.uses, |c| {
            ends(&c.pcurve) == Some((uv[i], uv[(i + 1) % 4]))
                && matches!(c.pcurve, PCurve2D::Line { .. })
        })
        .copied()
    };
    Ok([slot(0)?, slot(1)?, slot(2)?, slot(3)?])
}
fn curve_pcurve(plane: PCurve2D, orientation: Orientation) -> R<PCurve2D> {
    let PCurve2D::NurbsCurve {
        degree,
        mut knots,
        mut control_points,
        domain,
    } = plane
    else {
        return Err(unsupported("expected owned exact planar NURBS pcurve"));
    };
    if orientation == Orientation::Reversed {
        let s = add(domain.min, domain.max)
            .ok_or_else(|| unsupported("cannot reverse planar trim parameter"))?;
        knots = knots
            .into_iter()
            .rev()
            .map(|t| {
                add(s, -t).ok_or_else(|| unsupported("nonrepresentable reversed planar trim knot"))
            })
            .collect::<R<_>>()?;
        control_points.reverse();
    }
    Ok(PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        domain,
    })
}

/// Reusable exact rank proof for a planar graph segment. Select this only
/// for a genuinely curved geometric seam, not a legacy line represented
/// by an affine pcurve. Handles already go through the native link checker.
pub(crate) fn planar_graph_candidate(b: &BrepBodyV2) -> bool {
    if !matches!(b.shells.as_slice(),[shell] if shell.kind==ShellKind::Open)
        || !matches!(b.faces.as_slice(),[f] if matches!(f.surface,Surface3D::Plane{..}))
        || b.coedges.len() != 4
    {
        return false;
    }
    let mut splines = b.coedges.iter().filter_map(|c| {
        if let PCurve2D::NurbsCurve { control_points, .. } = &c.pcurve {
            Some(control_points)
        } else {
            None
        }
    });
    let Some(p) = splines.next() else {
        return false;
    };
    if splines.next().is_some() {
        return false;
    }
    match (p.first(), p.last()) {
        (Some(a), Some(z)) => {
            let [dx, dy] = [z.position[0] - a.position[0], z.position[1] - a.position[1]];
            p.iter().any(|x| {
                dx * (x.position[1] - a.position[1]) != dy * (x.position[0] - a.position[0])
            })
        }
        _ => false,
    }
}

/// Prove the full traced boundary is a simple, positively wound region.
/// Positive homogeneous weights and strict increasing/decreasing graph
/// poles give a global derivative sign. Consequently the spline cannot
/// cross either end line except at its endpoint or reach the far edge.
pub(crate) fn certify_planar_graph_trim(b: &BrepBodyV2, t: f64) -> R<()> {
    let [face] = b.faces.as_slice() else {
        return Err(unsupported("expected one bounded plane"));
    };
    let q = quad(b, &face.id)?;
    certify_graph_ring(b, face, q.uses, t, true)
}
pub(crate) fn certify_owned_graph_ring(
    b: &BrepBodyV2,
    face: &Face,
    uses: [&Coedge; 4],
    t: f64,
) -> R<()> {
    certify_graph_ring(b, face, uses, t, false)
}

fn planar_support_domain(points: impl IntoIterator<Item = Uv>) -> SurfaceDomain {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let range = |k: usize| ParameterRange { min: lo[k], max: hi[k] };
    SurfaceDomain { u: range(0), v: range(1) }
}

fn certify_graph_ring(
    b: &BrepBodyV2,
    face: &Face,
    uses: [&Coedge; 4],
    t: f64,
    open_support_hull: bool,
) -> R<()> {
    if face.orientation != Orientation::Forward || !face.inner_loops.is_empty() {
        return Err(unsupported("expected forward simple cap ring"));
    }
    let Surface3D::Plane { frame } = face.surface else {
        return Err(unsupported("expected graph plane"));
    };
    RigidPlacement::try_from(frame)?;
    let seam = uses
        .iter()
        .position(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
        .ok_or_else(|| unsupported("missing graph master"))?;
    let use_at = |i| uses[(seam + i) % 4];
    let [s, e0, far, e1] = [use_at(0), use_at(1), use_at(2), use_at(3)];
    let (a, z) = ends(&s.pcurve).ok_or_else(|| unsupported("empty planar graph seam"))?;
    let ends_line = |c: &Coedge| match c.pcurve {
        PCurve2D::Line { start, end, domain } if domain == UNIT => Ok((start, end)),
        _ => Err(unsupported("requires three exact linear side trims")),
    };
    let (z1, q1) = ends_line(e0)?;
    let (q2, q0) = ends_line(far)?;
    let (q3, a1) = ends_line(e1)?;
    if z != z1 || q1 != q2 || q0 != q3 || a != a1 {
        return Err(unsupported("planar graph pcurves do not exactly close"));
    }
    let k = (0..2)
        .find(|&i| z[i] != a[i] && z[i] == q1[i] && a[i] == q0[i] && q0[1 - i] == q1[1 - i])
        .ok_or_else(|| unsupported("seam does not span opposite sides in the native chart"))?;
    let j = 1 - k;
    let asc = z[k] > a[k];
    let high = q0[j] > a[j];
    if (asc == high) != (k == 0) || (z[k] - a[k]).abs() <= t {
        return Err(unsupported("degenerate or reversed planar graph region"));
    }
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        domain,
    } = &s.pcurve
    else {
        return Err(unsupported("missing exact seam basis"));
    };
    let master = edge(b, s)?;
    let Curve3D::NurbsCurve { curve } = &master.curve else {
        return Err(unsupported("planar seam lost its spatial master spline"));
    };
    curve.validate()?;
    let [lo, hi] = [curve.domain().0, curve.domain().1];
    if curve.closed
        || *degree == 0
        || curve.degree != *degree
        || curve.control_points.len() != control_points.len()
        || curve.knots[..=curve.degree].iter().any(|&k| k != lo)
        || curve.knots[curve.control_points.len()..]
            .iter()
            .any(|&k| k != hi)
        || curve.control_points.len() != curve.degree + 1
        || *domain != master.domain
        || master.domain != (ParameterRange { min: lo, max: hi })
    {
        return Err(unsupported(
            "requires one continuous clamped rational seam over its full domain",
        ));
    }
    // Use the same original degree, knot vector and homogeneous weights in
    // both charts, with exact reversal for the oppositely directed use.
    let master_uv = curve
        .control_points
        .iter()
        .map(|p| WeightedUv {
            position: [p.pos.x, p.pos.y],
            weight: p.weight,
        })
        .collect();
    let oriented = curve_pcurve(
        PCurve2D::NurbsCurve {
            degree: curve.degree,
            knots: curve.knots.clone(),
            control_points: master_uv,
            domain: master.domain,
        },
        s.orientation,
    )?;
    let PCurve2D::NurbsCurve {
        knots: expected, ..
    } = oriented
    else {
        return Err(unsupported("lost exact basis"));
    };
    if *knots != expected
        || !control_points.windows(2).all(|w| {
            if asc {
                w[0].position[k] < w[1].position[k]
            } else {
                w[0].position[k] > w[1].position[k]
            }
        })
    {
        return Err(unsupported("cannot certify monotone seam basis"));
    }
    for (i, cp) in control_points.iter().enumerate() {
        let model = curve.control_points[if s.orientation == Orientation::Forward {
            i
        } else {
            control_points.len() - i - 1
        }];
        let q = cp.position;
        if model.weight != cp.weight
            || lift(frame, q)? != model.pos
            || (!open_support_hull && (q[j] < a[j].min(z[j]) || q[j] > a[j].max(z[j])))
            || (if high { q0[j] - q[j] } else { q[j] - q0[j] }) <= t
        {
            return Err(unsupported(
                "plane seam proof lost exact lift, endpoint extrema or far clearance",
            ));
        }
    }
    // Open sheets use the canonical positive-weight pole hull as finite
    // support, not as the physical region. The owned pcurve above is its
    // true boundary; the closed heightfield keeps its endpoint-extrema proof.
    let extra = control_points.iter().filter(|_| open_support_hull).map(|p| p.position);
    if face.domain != planar_support_domain([a, z, q0, q1].into_iter().chain(extra)) {
        return Err(unsupported(
            "planar graph face domain is not its certified support envelope",
        ));
    }
    for c in [s, e0, far, e1] {
        let e = edge(b, c)?;
        let [mut first, mut last] = vertices(b, e)?;
        if c.orientation == Orientation::Reversed {
            std::mem::swap(&mut first, &mut last);
        }
        let (a, z) = ends(&c.pcurve).ok_or_else(|| unsupported("missing planar boundary ends"))?;
        if lift(frame, a)? != first.position || lift(frame, z)? != last.position {
            return Err(unsupported(
                "planar graph topology endpoints disagree with native chart",
            ));
        }
        if let PCurve2D::Line { .. } = c.pcurve {
            let [x, y] = if c.orientation == Orientation::Forward {
                [first.position, last.position]
            } else {
                [last.position, first.position]
            };
            if e.domain != UNIT || !matches!(e.curve,Curve3D::Line{start,end} if start==x && end==y)
            {
                return Err(unsupported("linear planar graph side not exact"));
            }
        } else {
            let [x, y] = vertices(b, e)?;
            if curve.control_points.first().map(|p| p.pos) != Some(x.position)
                || curve.control_points.last().map(|p| p.pos) != Some(y.position)
            {
                return Err(unsupported(
                    "spatial master endpoints do not own the seam vertices",
                ));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixedTrimBodies {
    pub section: MixedPlaneSection,
    /// [NURBS, plane] × [low, high] in each source chart's cut coordinate.
    pub sheets: [[BrepBodyV2; 2]; 2],
    /// The four persistent copies of one shared geometric master in
    /// independent open bodies; they are not falsely sewn into a solid.
    pub seam_edges: [[EdgeId; 2]; 2],
    pub evolution: TopologyEvolution,
}

fn normalize_cut_axis(s: &mut NurbsSurface, axis: &IsoAxis) -> R<()> {
    // Known exact reparameterization of a clamped SINGLE Bezier span.
    // The original interval remains in the intersection receipt; the
    // longitudinal master basis and all spatial poles remain unchanged.
    let (knots, degree) = match axis {
        IsoAxis::U => (&mut s.knots_u, s.degree_u),
        IsoAxis::V => (&mut s.knots_v, s.degree_v),
    };
    let (lo, hi) = (knots.first().copied(), knots.last().copied());
    if !(matches!((lo,hi),(Some(a),Some(z)) if a.is_finite()&&z.is_finite()&&a<z)
        && knots.len() == 2 * (degree + 1)
        && knots[..=degree].iter().all(|&k| Some(k) == lo)
        && knots[degree + 1..].iter().all(|&k| Some(k) == hi))
    {
        return Err(unsupported(
            "only a complete restricted Bezier span can be reparameterized",
        ));
    }
    knots[..=degree].fill(0.);
    knots[degree + 1..].fill(1.);
    Ok(())
}

fn materialize_roof(
    id: BodyId,
    mut s: NurbsSurface,
    placement: RigidPlacement,
    axis: &IsoAxis,
    t: f64,
) -> R<BrepBodyV2> {
    normalize_cut_axis(&mut s, axis)?;
    let ranges = |lo, hi| ParameterRange { min: lo, max: hi };
    let ((u0, u1), (v0, v1)) = (s.domain_u(), s.domain_v());
    let dom = SurfaceDomain {
        u: ranges(u0, u1),
        v: ranges(v0, v1),
    };
    let ids = [
        0,
        (s.num_u - 1) * s.num_v,
        s.num_u * s.num_v - 1,
        s.num_v - 1,
    ];
    let corners = ids.map(|i| s.control_points[i].pos);
    use crate::brep::{surface_u_curve as u, surface_v_curve as v};
    let bs = [u(&s, 0), v(&s, s.num_u - 1), u(&s, s.num_v - 1), v(&s, 0)].map(|curve| {
        let (a, z) = curve.domain();
        (Curve3D::NurbsCurve { curve }, ranges(a, z))
    });
    let mut b = super::super::sweep_extrude::patch(
        id,
        Surface3D::NurbsSurface { surface: s },
        dom,
        corners,
        bs,
        t,
    )?;
    b.placement = placement;
    super::super::validate::validate(&b, t)?;
    Ok(b)
}
fn materialize_plane(
    id: BodyId,
    placement: RigidPlacement,
    frame: Plane,
    uv: [Uv; 4],
    slot: usize,
    master: &Curve3D,
    pc: &PCurve2D,
    t: f64,
) -> R<BrepBodyV2> {
    let (a, z) = ends(pc).ok_or_else(|| unsupported("missing plane seam chart endpoints"))?;
    let mut verts = Vec::with_capacity(4);
    for (n, uv) in uv.iter().copied().enumerate() {
        verts.push(Vertex {
            id: VertexId(format!("vertex:{n}")),
            position: lift(frame, uv)?,
        });
    }
    let mut es = vec![];
    let mut cs = vec![];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (e, c) = (EdgeId(format!("edge:{i}")), CoedgeId(format!("use:{i}")));
        let (range, o, p, cv) = if i == slot {
            let direction = if (uv[i], uv[j]) == (a, z) {
                Orientation::Forward
            } else if (uv[i], uv[j]) == (z, a) {
                Orientation::Reversed
            } else {
                return Err(unsupported("plane trim starts on an unrelated side"));
            };
            let PCurve2D::NurbsCurve { domain, .. } = pc else {
                return Err(unsupported("missing plane spline pcurve"));
            };
            (
                *domain,
                direction,
                curve_pcurve(pc.clone(), direction)?,
                master.clone(),
            )
        } else {
            (
                UNIT,
                Orientation::Forward,
                PCurve2D::Line {
                    start: uv[i],
                    end: uv[j],
                    domain: UNIT,
                },
                Curve3D::Line {
                    start: verts[i].position,
                    end: verts[j].position,
                },
            )
        };
        let (x, y) = if o == Orientation::Forward {
            (i, j)
        } else {
            (j, i)
        };
        es.push(Edge {
            id: e.clone(),
            start: verts[x].id.clone(),
            end: verts[y].id.clone(),
            curve: cv,
            domain: range,
        });
        cs.push(Coedge {
            id: c,
            edge: e,
            twin: None,
            orientation: o,
            pcurve: p,
        });
    }
    let PCurve2D::NurbsCurve { control_points, .. } = pc else {
        return Err(unsupported("missing plane spline pcurve"));
    };
    let domain = planar_support_domain(uv.into_iter().chain(control_points.iter().map(|p| p.position)));
    let f = FaceId("face:trim".into());
    let l = LoopId("loop:trim".into());
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId("shell:trim".into()),
            kind: ShellKind::Open,
            faces: vec![f.clone()],
        }],
        faces: vec![Face {
            id: f,
            surface: Surface3D::Plane { frame },
            domain,
            orientation: Orientation::Forward,
            outer_loop: Some(l.clone()),
            inner_loops: vec![],
        }],
        loops: vec![Loop {
            id: l,
            coedges: cs.iter().map(|c| c.id.clone()).collect(),
        }],
        coedges: cs,
        edges: es,
        vertices: verts,
    };
    super::super::validate::validate(&body, t)?;
    Ok(body)
}

fn side_slots(u_cut: bool) -> [[Option<usize>; 4]; 2] {
    if u_cut {
        [
            [Some(0), None, Some(2), Some(3)],
            [Some(0), Some(1), Some(2), None],
        ]
    } else {
        [
            [Some(0), Some(1), None, Some(3)],
            [None, Some(1), Some(2), Some(3)],
        ]
    }
}
fn seam_index(slots: [Option<usize>; 4]) -> R<usize> {
    slots
        .iter()
        .position(Option::is_none)
        .ok_or_else(|| unsupported("missing generated seam"))
}
fn plane_piece_uv(
    d: SurfaceDomain,
    side: PlaneSeamDirection,
    pc: &PCurve2D,
) -> R<(bool, [[Uv; 4]; 2])> {
    let (a, z) = ends(pc).ok_or_else(|| unsupported("plane seam lacks exact endpoints"))?;
    let (k, reverse) = match side {
        PlaneSeamDirection::UMinToUMax => (0, false),
        PlaneSeamDirection::UMaxToUMin => (0, true),
        PlaneSeamDirection::VMinToVMax => (1, false),
        PlaneSeamDirection::VMaxToVMin => (1, true),
    };
    let [lo, hi] = if reverse { [z, a] } else { [a, z] };
    let [a, b, c, d] = corners(d);
    match k {
        0 if a[0] == lo[0] && b[0] == hi[0] => Ok((false, [[a, b, hi, lo], [lo, hi, c, d]])),
        1 if a[1] == lo[1] && c[1] == hi[1] => Ok((true, [[a, lo, hi, d], [lo, b, c, hi]])),
        _ => Err(unsupported(
            "exact seam did not bind the claimed opposite chart sides",
        )),
    }
}

/// Split two independently owned natural rectangular faces in a common
/// rigid frame, using one full certified analytic-plane/NURBS intersection.
/// The four outputs are independently persisted certified OPEN sheets.
/// The planar sides retain the genuine NURBS intersection as their spatial
/// master and a face-owned directed rational pcurve (no fitted polylines).
pub fn split_nurbs_plane_bodies(
    roof: &BrepBodyV2,
    rf: &FaceId,
    plane: &BrepBodyV2,
    pf: &FaceId,
    ids: [[BodyId; 2]; 2],
    t: f64,
) -> R<Option<MixedTrimBodies>> {
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a positive length".into(),
        });
    }
    if roof.id == plane.id || roof.placement != plane.placement {
        return Err(unsupported(
            "requires two distinct bodies in the same proved rigid placement",
        ));
    }
    let mut used = BTreeSet::from([&roof.id, &plane.id]);
    if ids
        .iter()
        .flatten()
        .any(|id| id.0.trim().is_empty() || id.0.chars().any(char::is_control) || !used.insert(id))
    {
        return Err(BrepV2Error::InvalidParameter {
            field: "result body ids",
            reason: "four distinct fresh nonempty body IDs required".into(),
        });
    }
    super::super::validate::validate(roof, t)?;
    super::super::validate::validate(plane, t)?;
    let rq = quad(roof, rf)?;
    let pq = quad(plane, pf)?;
    let source_uses = [natural(&rq)?, natural(&pq)?];
    let Surface3D::NurbsSurface { surface } = &rq.face.surface else {
        return Err(unsupported("first operand must own a natural NURBS face"));
    };
    let Surface3D::Plane { frame } = pq.face.surface else {
        return Err(unsupported("second operand must own a finite plane"));
    };
    let Some(section) = intersect_nurbs_plane_for_split(surface, frame, pq.face.domain)? else {
        return Ok(None);
    };
    let [lower, upper] = section.nurbs_subpatches.clone();
    let rz = side_slots(section.axis == IsoAxis::U);
    let (plane_u, pv) = plane_piece_uv(pq.face.domain, section.plane_side, &section.plane_pcurve)?;
    let pz = side_slots(plane_u);
    let [[ra, rb], [pa, pb]] = ids;
    let [pl, ph] = pv;
    let sheets = [
        [
            materialize_roof(ra, lower, roof.placement, &section.axis, t)?,
            materialize_roof(rb, upper, roof.placement, &section.axis, t)?,
        ],
        [
            materialize_plane(
                pa,
                plane.placement,
                frame,
                pl,
                seam_index(pz[0])?,
                &section.master,
                &section.plane_pcurve,
                t,
            )?,
            materialize_plane(
                pb,
                plane.placement,
                frame,
                ph,
                seam_index(pz[1])?,
                &section.master,
                &section.plane_pcurve,
                t,
            )?,
        ],
    ];
    let mut seam_edges: [[EdgeId; 2]; 2] =
        std::array::from_fn(|_| std::array::from_fn(|_| EdgeId(String::new())));
    let mut evolution = TopologyEvolution::default();
    let slots = [rz, pz];
    for (op, (source, sq)) in [(roof, rq), (plane, pq)].into_iter().enumerate() {
        use TopologyId as T;
        let mut linked = BTreeMap::<TopologyId, BTreeSet<(BodyId, TopologyId)>>::new();
        for side in 0..2 {
            let out = &sheets[op][side];
            let oq = quad(out, &out.faces[0].id)?;
            let out_uses = if op == 0 { natural(&oq)? } else { oq.uses };
            let mut mapped = BTreeSet::new();
            let mut preserve = |a: T, z: T| {
                mapped.insert(z.clone());
                linked.entry(a).or_default().insert((out.id.clone(), z));
            };
            preserve(T::Body(source.id.clone()), T::Body(out.id.clone()));
            preserve(T::Shell(sq.shell.id.clone()), T::Shell(oq.shell.id.clone()));
            preserve(T::Face(sq.face.id.clone()), T::Face(oq.face.id.clone()));
            preserve(T::Loop(sq.ring.id.clone()), T::Loop(oq.ring.id.clone()));
            for (i, j) in slots[op][side].into_iter().enumerate() {
                let c = out_uses[i];
                let e = edge(out, c)?;
                if let Some(j) = j {
                    let prior = source_uses[op][j];
                    let pe = edge(source, prior)?;
                    preserve(T::Coedge(prior.id.clone()), T::Coedge(c.id.clone()));
                    preserve(T::Edge(pe.id.clone()), T::Edge(e.id.clone()));
                    // Corners carry source identity only when the exact
                    // corresponding edge endpoint was retained; generated
                    // intersection endpoints cannot acquire false ancestry.
                    for x in vertices(out, e)? {
                        for a in vertices(source, pe)? {
                            if a.position == x.position {
                                preserve(T::Vertex(a.id.clone()), T::Vertex(x.id.clone()));
                            }
                        }
                    }
                } else {
                    if e.curve != section.master {
                        return Err(unsupported(
                            "materialized seam no longer equals the original section master",
                        ));
                    }
                    seam_edges[op][side] = e.id.clone();
                }
            }
            for z in out
                .edges
                .iter()
                .map(|x| T::Edge(x.id.clone()))
                .chain(out.coedges.iter().map(|x| T::Coedge(x.id.clone())))
                .chain(out.vertices.iter().map(|x| T::Vertex(x.id.clone())))
            {
                if !mapped.contains(&z) {
                    evolution.created.push(handle(&out.id, z));
                }
            }
        }
        let count = 4 + source.edges.len() + source.coedges.len() + source.vertices.len();
        if linked.len() != count {
            return Err(unsupported("mixed trim source ancestry not exhaustive"));
        }
        for (from, children) in linked {
            let from = handle(&source.id, from);
            let into: Vec<_> = children
                .into_iter()
                .map(|(body, entity)| TopologyRef { body, entity })
                .collect();
            if let [to] = into.as_slice() {
                evolution.preserved.push(PreservedTopology {
                    from,
                    to: to.clone(),
                });
            } else {
                evolution.split.push(SplitTopology { from, into });
            }
        }
    }
    Ok(Some(MixedTrimBodies {
        section,
        sheets,
        seam_edges,
        evolution,
    }))
}

/// Closed results of an exact vertical plane partition of a certified
/// rectangular polynomial heightfield solid. Each shared cap is a true
/// planar face in a separately closed material solid (not two open sheets).
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedHeightfieldSplit {
    /// The plane pcurve stays in the cutter's original absolute UV chart.
    /// `section.plane_side` names the edges of this certified private window,
    /// not persistent edges of the cutter, when the author supplied an oversized plane.
    pub cutter_window: SurfaceDomain,
    pub section: MixedPlaneSection,
    pub bodies: [BrepBodyV2; 2],
    pub cut_faces: [FaceId; 2],
    /// Exact body-qualified provenance from the source material only.
    /// The finite cutter is never consumed or assigned a synthetic ancestor.
    pub evolution: TopologyEvolution,
}

fn plane_normal(face: &Face) -> Option<Vec3> {
    if let Surface3D::Plane { frame } = face.surface {
        Some(if face.orientation == Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        })
    } else {
        None
    }
}
fn chart_axis(a: Vec3) -> Option<usize> {
    let xyz = xyz(a);
    (0..3).find(|&i| xyz[i].abs() == 1. && (0..3).all(|k| k == i || xyz[k] == 0.))
}
fn dot_exact(lhs: Vec3, rhs: Vec3) -> Option<f64> {
    let [a, b, c] = xyz(lhs);
    let [x, y, z] = xyz(rhs);
    add(add(mul(a, x)?, mul(b, y)?)?, mul(c, z)?)
}
fn add_vec(a: Vec3, b: Vec3) -> Option<Vec3> {
    Some(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}
fn scale_exact(a: Vec3, k: f64) -> Option<Vec3> {
    Some(Vec3::new(mul(a.x, k)?, mul(a.y, k)?, mul(a.z, k)?))
}
fn uv_of(frame: Plane, p: Vec3) -> Option<Uv> {
    let q = add_vec(p, -frame.origin)?;
    Some([dot_exact(q, frame.x_axis)?, dot_exact(q, frame.y_axis)?])
}

/// Select a private certificate window, not a new editable cutter. The
/// parent is its canonical positive rectangular graph over a z=0 floor.
/// Every material column met by the plane lies inside these four corners.
/// Projecting their rectangle by an exact cardinal chart is affine, so
/// containment of all corners proves containment of the entire material.
fn closed_cutter_window(
    frame: Plane,
    authored: SurfaceDomain,
    axis: IsoAxis,
    far: Vec3,
    max_h: f64,
) -> R<Option<SurfaceDomain>> {
    let (fixed, stock_span, length, tangent) = match axis {
        IsoAxis::U => (frame.origin.x, far.x, far.y, 1),
        IsoAxis::V => (frame.origin.y, far.y, far.x, 0),
    };
    let across = match [chart_axis(frame.x_axis), chart_axis(frame.y_axis)] {
        [Some(h), Some(2)] if h == tangent => 0,
        [Some(2), Some(h)] if h == tangent => 1,
        _ => return Err(unsupported("cutter needs an exact cardinal vertical chart")),
    };
    if fixed < 0. || fixed > stock_span {
        return Ok(None);
    }
    let pnt = |along, height| match axis {
        IsoAxis::U => Vec3::new(fixed, along, height),
        IsoAxis::V => Vec3::new(along, fixed, height),
    };
    let mut material = [ParameterRange {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
    }; 2];
    for point in [
        pnt(0., 0.),
        pnt(length, 0.),
        pnt(0., max_h),
        pnt(length, max_h),
    ] {
        let uv = uv_of(frame, point).ok_or_else(|| {
            unsupported("finite cutter material extent is not exactly representable")
        })?;
        for (b, x) in material.iter_mut().zip(uv) {
            b.min = b.min.min(x);
            b.max = b.max.max(x);
        }
    }
    let mut window = [authored.u, authored.v];
    if material
        .iter()
        .zip(window)
        .any(|(m, b)| m.min > b.max || m.max < b.min)
    {
        return Ok(None);
    }
    if !material
        .iter()
        .zip(window)
        .all(|(m, b)| m.min < m.max && b.min <= m.min && m.max <= b.max)
    {
        return Err(unsupported(
            "finite cutter does not cover the complete material cap",
        ));
    }
    // Only restrict the transverse interval. The existing section proof
    // still enforces its strict vertical side clearance against the actual
    // authored bounds and retains the original chart origin, axes and UVs.
    window[across] = material[across];
    Ok(Some(SurfaceDomain {
        u: window[0],
        v: window[1],
    }))
}

/// IDs are independent of the geometric support. Check the exact
/// canonical parent, allowing copied IDs while still failing closed on
/// graph shapes without the known positive-hull/floor construction proof.
pub(super) fn same_heightfield_parent(source: &BrepBodyV2, canonical: &BrepBodyV2) -> R<()> {
    if source.placement != canonical.placement
        || source.shells.len() != 1
        || source.shells[0].kind != ShellKind::Outer
        || source.faces.len() != 6
        || source.vertices.len() != canonical.vertices.len()
        || source.edges.len() != canonical.edges.len()
        || source.faces.len() != canonical.faces.len()
    {
        return Err(unsupported(
            "requires the exact rectangular heightfield material certificate",
        ));
    }
    for v in &source.vertices {
        one(&canonical.vertices, |p| p.position == v.position)?;
    }
    for f in &source.faces {
        let other = one(&canonical.faces, |p| {
            p.surface == f.surface && p.domain == f.domain && p.orientation == f.orientation
        })?;
        let source_ring = one(&source.loops, |l| Some(&l.id) == f.outer_loop.as_ref())?;
        let other_ring = one(&canonical.loops, |l| {
            Some(&l.id) == other.outer_loop.as_ref()
        })?;
        if !f.inner_loops.is_empty() || source_ring.coedges.len() != other_ring.coedges.len() {
            return Err(unsupported(
                "heightfield material boundary has an extra or missing trim",
            ));
        }
        for id in &source_ring.coedges {
            let c = one(&source.coedges, |x| &x.id == id)?;
            let e = edge(source, c)?;
            let p = one(&canonical.coedges, |q| {
                other_ring.coedges.contains(&q.id) && q.pcurve == c.pcurve
            })?;
            let pe = edge(canonical, p)?;
            let directed = |co: &Coedge, endpoints: [&Vertex; 2]| {
                let [a, z] = endpoints.map(|v| v.position);
                if co.orientation == Orientation::Forward {
                    [a, z]
                } else {
                    [z, a]
                }
            };
            let authored_line = |co: &Coedge, rail: &Edge| match rail.curve {
                Curve3D::Line { start, end } => Some(if co.orientation == Orientation::Forward {
                    [start, end]
                } else {
                    [end, start]
                }),
                _ => None,
            };
            let expected = authored_line(p, pe);
            if expected.is_none()
                || authored_line(c, e) != expected
                || e.domain != pe.domain
                || directed(c, vertices(source, e)?) != directed(p, vertices(canonical, pe)?)
            {
                return Err(unsupported(
                    "heightfield material boundary is not the exact canonical rail",
                ));
            }
        }
    }
    Ok(())
}

fn topo_keys(b: &BrepBodyV2) -> BTreeSet<TopologyId> {
    use TopologyId as T;
    [T::Body(b.id.clone())]
        .into_iter()
        .chain(b.shells.iter().map(|x| T::Shell(x.id.clone())))
        .chain(b.faces.iter().map(|x| T::Face(x.id.clone())))
        .chain(b.loops.iter().map(|x| T::Loop(x.id.clone())))
        .chain(b.coedges.iter().map(|x| T::Coedge(x.id.clone())))
        .chain(b.edges.iter().map(|x| T::Edge(x.id.clone())))
        .chain(b.vertices.iter().map(|x| T::Vertex(x.id.clone())))
        .collect()
}
fn require_unique<T>(mut i: impl Iterator<Item = T>) -> R<Option<T>> {
    let first = i.next();
    if i.next().is_some() {
        return Err(unsupported("ambiguous exact closed-trim ancestry"));
    }
    Ok(first)
}
fn between_on_line(p: Vec3, a: Vec3, b: Vec3) -> Option<bool> {
    let [ap, bp, pp] = [a, b, p].map(xyz);
    if (0..3).any(|i| pp[i] < ap[i].min(bp[i]) || pp[i] > ap[i].max(bp[i])) {
        return Some(false);
    }
    let d = xyz(add_vec(b, -a)?);
    let q = xyz(add_vec(p, -a)?);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if mul(d[i], q[j])? != mul(d[j], q[i])? {
            return Some(false);
        }
    }
    Some(true)
}

fn closed_partition_evolution(
    source: &BrepBodyV2,
    roof: &FaceId,
    pieces: &[BrepBodyV2; 2],
    caps: &[FaceId; 2],
    offset: Vec3,
) -> R<TopologyEvolution> {
    use TopologyId as T;
    let all_source = topo_keys(source);
    let mut descendants = BTreeMap::<TopologyId, BTreeSet<(BodyId, TopologyId)>>::new();
    let mut evo = TopologyEvolution::default();
    for (side, out) in pieces.iter().enumerate() {
        let r = if side == 0 { Vec3::zero() } else { offset };
        let original_position =
            |p| add_vec(p, r).ok_or_else(|| unsupported("closed-trim lineage rebase is not exact"));
        let mut linked = BTreeMap::new();
        let all_out = topo_keys(out);
        let mut link = |from: T, to: T| {
            if !all_source.contains(&from)
                || !all_out.contains(&to)
                || linked.insert(to, from).is_some()
            {
                return Err(unsupported("foreign or conflicting closed-trim ancestry"));
            }
            Ok(())
        };
        link(T::Body(source.id.clone()), T::Body(out.id.clone()))?;
        link(
            T::Shell(source.shells[0].id.clone()),
            T::Shell(out.shells[0].id.clone()),
        )?;
        for v in &out.vertices {
            let p = original_position(v.position)?;
            if let Some(a) = require_unique(source.vertices.iter().filter(|a| a.position == p))? {
                link(T::Vertex(a.id.clone()), T::Vertex(v.id.clone()))?;
            }
        }
        let mut parent_rails = BTreeMap::new();
        for e in &out.edges {
            let [a, b] = vertices(out, e)?;
            let (a, b) = (
                original_position(a.position)?,
                original_position(b.position)?,
            );
            let mut owners = vec![];
            for prior in &source.edges {
                let [x, y] = vertices(source, prior)?;
                let (x, y) = (x.position, y.position);
                let left = between_on_line(a, x, y);
                let right = between_on_line(b, x, y);
                match (left, right) {
                    (Some(true), Some(true)) => owners.push(prior),
                    (Some(false), _) | (_, Some(false)) => {}
                    _ => {
                        return Err(unsupported(
                            "closed-trim edge restriction cannot be certified exactly",
                        ))
                    }
                }
            }
            if let Some(prior) = require_unique(owners.into_iter())? {
                link(T::Edge(prior.id.clone()), T::Edge(e.id.clone()))?;
                parent_rails.insert(e.id.clone(), prior.id.clone());
            }
        }
        for f in &out.faces {
            if f.id == caps[side] {
                continue;
            }
            let original = if matches!(f.surface, Surface3D::NurbsSurface { .. }) {
                one(&source.faces, |candidate| &candidate.id == roof)?
            } else {
                let n = plane_normal(f)
                    .ok_or_else(|| unsupported("foreign closed-trim boundary surface"))?;
                one(&source.faces, |candidate| {
                    plane_normal(candidate) == Some(n)
                })?
            };
            link(T::Face(original.id.clone()), T::Face(f.id.clone()))?;
            let sl = one(&source.loops, |r| {
                Some(&r.id) == original.outer_loop.as_ref()
            })?;
            let ol = one(&out.loops, |r| Some(&r.id) == f.outer_loop.as_ref())?;
            link(T::Loop(sl.id.clone()), T::Loop(ol.id.clone()))?;
            for cid in &ol.coedges {
                let c = one(&out.coedges, |c| &c.id == cid)?;
                let Some(authored) = parent_rails.get(&c.edge) else {
                    continue;
                };
                let parent = one(&source.coedges, |p| {
                    p.edge == *authored && sl.coedges.contains(&p.id)
                })?;
                let tangent = |b: &BrepBodyV2, c: &Coedge| -> R<Vec3> {
                    let [a, z] = vertices(b, edge(b, c)?)?;
                    let d = add_vec(z.position, -a.position)
                        .ok_or_else(|| unsupported("inexact coedge lineage direction"))?;
                    Ok(if c.orientation == Orientation::Forward {
                        d
                    } else {
                        -d
                    })
                };
                let a = xyz(tangent(source, parent)?);
                let d = xyz(tangent(out, c)?);
                let k = a
                    .iter()
                    .position(|&x| x != 0.)
                    .ok_or_else(|| unsupported("collapsed authored coedge"))?;
                if d[k] == 0. || (a[k] > 0.) != (d[k] > 0.) {
                    return Err(unsupported("closed-trim coedge changed authored traversal"));
                }
                link(T::Coedge(parent.id.clone()), T::Coedge(c.id.clone()))?;
            }
        }
        for to in all_out {
            if let Some(from) = linked.remove(&to) {
                descendants
                    .entry(from)
                    .or_default()
                    .insert((out.id.clone(), to));
            } else {
                evo.created.push(handle(&out.id, to));
            }
        }
        if !linked.is_empty() {
            return Err(unsupported("unaccounted closed-trim result handles"));
        }
    }
    if descendants.keys().cloned().collect::<BTreeSet<_>>() != all_source {
        return Err(unsupported(
            "closed split does not exhaustively account for source topology",
        ));
    }
    for (from, children) in descendants {
        let from = handle(&source.id, from);
        let into: Vec<_> = children
            .into_iter()
            .map(|(body, entity)| TopologyRef { body, entity })
            .collect();
        if let [to] = into.as_slice() {
            evo.preserved.push(PreservedTopology {
                from,
                to: to.clone(),
            });
        } else {
            evo.split.push(SplitTopology { from, into });
        }
    }
    Ok(evo)
}

/// Materialize an exactly representable vertical cut of a canonical
/// rectangular heightfield when its entire intersection eave is affine.
/// First prove the parent material certificate, full finite cutter coverage
/// and an exact homogeneous section; then close both pieces with the same
/// generic heightfield constructor. A curved section is explicitly refused,
/// not capped by a chord. Unequal roof weights need a distinct closed proof.
pub fn split_heightfield_by_plane(
    solid: &BrepBodyV2,
    roof: &FaceId,
    cutter: &BrepBodyV2,
    plane: &FaceId,
    ids: [BodyId; 2],
    t: f64,
) -> R<Option<ClosedHeightfieldSplit>> {
    use super::super::{sweep_extrude::create_heightfield_solid, validate::validate};
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a positive length".into(),
        });
    }
    if solid.id == cutter.id || solid.placement != cutter.placement {
        return Err(unsupported(
            "split needs distinct operands in one exact rigid frame",
        ));
    }
    if ids[0] == ids[1]
        || ids.iter().any(|id| {
            id.0.trim().is_empty()
                || id.0.chars().any(char::is_control)
                || id == &solid.id
                || id == &cutter.id
        })
    {
        return Err(BrepV2Error::InvalidParameter {
            field: "result body ids",
            reason: "expected two distinct fresh body IDs".into(),
        });
    }
    validate(solid, t)?;
    validate(cutter, t)?;
    let top = one(&solid.faces, |f| &f.id == roof)?;
    let Surface3D::NurbsSurface { surface } = &top.surface else {
        return Err(unsupported(
            "selected source face is not a heightfield roof",
        ));
    };
    if surface.num_u < 2
        || surface.num_v < 2
        || surface.num_u.checked_mul(surface.num_v) != Some(surface.control_points.len())
        || surface.control_points.iter().any(|p| p.weight != 1.)
    {
        return Err(unsupported(
            "certified closed split requires unit-weight polynomial heightfield controls",
        ));
    }
    let far = surface
        .control_points
        .last()
        .ok_or_else(|| unsupported("empty heightfield roof"))?
        .pos;
    let world = solid.placement.frame();
    let rebuilt = create_heightfield_solid(solid.id.clone(), world, far.x, far.y, surface, t)?;
    same_heightfield_parent(solid, &rebuilt)?;
    let p = quad(cutter, plane)?;
    let _ = natural(&p)?;
    let Surface3D::Plane { frame } = p.face.surface else {
        return Err(unsupported("cutter is not a finite rectangle"));
    };
    let axis = match chart_axis(frame.normal) {
        Some(0) => IsoAxis::U,
        Some(1) => IsoAxis::V,
        _ => {
            return Err(unsupported(
                "closed heightfield cut must be vertical along a local horizontal axis",
            ))
        }
    };
    let max_h = surface
        .control_points
        .iter()
        .map(|p| p.pos.z)
        .fold(0., f64::max);
    let Some(cutter_window) = closed_cutter_window(frame, p.face.domain, axis, far, max_h)? else {
        return Ok(None);
    };
    let Some(section) = intersect_nurbs_plane(surface, frame, cutter_window)? else {
        return Ok(None);
    };
    if section.axis != axis {
        return Err(unsupported(
            "section does not partition the source material axis",
        ));
    }
    let Curve3D::NurbsCurve { curve } = &section.master else {
        return Err(unsupported("closed split missing full isoparametric seam"));
    };
    curve.validate()?;
    let a = curve
        .control_points
        .first()
        .ok_or_else(|| unsupported("empty seam"))?
        .pos;
    let z = curve
        .control_points
        .last()
        .ok_or_else(|| unsupported("empty seam"))?
        .pos;
    let direction = add_vec(z, -a).ok_or_else(|| unsupported("lost precision in affine seam"))?;
    let mut curved = false;
    for (i, p) in curve.control_points.iter().enumerate() {
        let left = add_vec(p.pos, -a).and_then(|d| scale_exact(d, curve.degree as f64));
        let right = scale_exact(direction, i as f64);
        if p.weight != 1. || left.is_none() || right.is_none() {
            return Err(unsupported("unrepresentable closed roof section"));
        }
        curved |= left != right;
    }
    let offset = if axis == IsoAxis::U {
        Vec3::new(a.x, 0., 0.)
    } else {
        Vec3::new(0., a.y, 0.)
    };
    let shifted = add_vec(
        world.origin,
        add_vec(
            scale_exact(world.x_axis, offset.x)
                .ok_or_else(|| unsupported("split frame displacement not exact"))?,
            scale_exact(world.y_axis, offset.y)
                .ok_or_else(|| unsupported("split frame displacement not exact"))?,
        )
        .ok_or_else(|| unsupported("split frame displacement not exact"))?,
    )
    .ok_or_else(|| unsupported("split placement is not exactly representable"))?;
    let pieces = [
        (Vec3::zero(), world),
        (
            offset,
            Plane {
                origin: shifted,
                ..world
            },
        ),
    ];
    let make = |id, mut s: NurbsSurface, (r, p): (Vec3, Plane), low| -> R<BrepBodyV2> {
        normalize_cut_axis(&mut s, &axis)?;
        for cp in &mut s.control_points {
            cp.pos =
                add_vec(cp.pos, -r).ok_or_else(|| unsupported("trim chart rebase is not exact"))?;
        }
        let far = s
            .control_points
            .last()
            .ok_or_else(|| unsupported("empty restricted material roof"))?
            .pos;
        let body = if curved {
            curved_cap::curved_child(id, s, p, &axis, low, t)?
        } else {
            create_heightfield_solid(id, p, far.x, far.y, &s, t)?
        };
        validate(&body, t)?;
        Ok(body)
    };
    let [l, r] = section.nurbs_subpatches.clone();
    let [i, j] = ids;
    let bodies = [make(i, l, pieces[0], true)?, make(j, r, pieces[1], false)?];
    let n = if axis == IsoAxis::U {
        Vec3::unit_x()
    } else {
        Vec3::unit_y()
    };
    let cap = |b: &BrepBodyV2, n: Vec3| {
        one(&b.faces, |f| plane_normal(f) == Some(n)).map(|f| f.id.clone())
    };
    let cut_faces = [cap(&bodies[0], n)?, cap(&bodies[1], -n)?];
    let evolution = closed_partition_evolution(solid, roof, &bodies, &cut_faces, offset)?;
    Ok(Some(ClosedHeightfieldSplit {
        cutter_window,
        section,
        bodies,
        cut_faces,
        evolution,
    }))
}

#[cfg(test)]
#[path = "mixed_trim_tests.rs"]
mod tests;

#[path = "mixed_curved_cap.rs"]
mod curved_cap;

#[cfg(test)]
mod open_graph_tests {
    use super::*;
    use crate::{ControlPoint, NurbsCurve};

    #[test]
    fn open_bowed_seam_uses_exact_master_inside_its_support_hull() {
        let frame = Plane {
            origin: Vec3::new(3., 0., 0.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        };
        let placement = RigidPlacement::try_from(Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let uv = [[0., 0.], [4., 0.], [4., 2.75], [0., 2.75]];
        let piece = |master_middle, chart_middle| {
            let knots = vec![0., 0., 0., 1., 1., 1.];
            let poles = |middle| [[0., 2.75], [2., middle], [4., 2.75]];
            let curve = NurbsCurve::new(
                2,
                knots.clone(),
                poles(master_middle)
                    .map(|q| ControlPoint::new(lift(frame, q).unwrap(), 1.))
                    .to_vec(),
                false,
            )
            .unwrap();
            let pc = PCurve2D::NurbsCurve {
                degree: 2,
                knots,
                control_points: poles(chart_middle)
                    .map(|position| WeightedUv { position, weight: 1. })
                    .to_vec(),
                domain: UNIT,
            };
            materialize_plane(
                BodyId("bowed".into()),
                placement,
                frame,
                uv,
                2,
                &Curve3D::NurbsCurve { curve },
                &pc,
                1e-9,
            )
        };

        let body = piece(4.75, 4.75).unwrap();
        assert_eq!(body.faces[0].domain.v, ParameterRange { min: 0., max: 4.75 });
        let Curve3D::NurbsCurve { curve } = &body.edges[2].curve else {
            panic!("missing exact master");
        };
        assert_eq!(curve.evaluate(0.5), Vec3::new(3., 2., 3.75));
        for (master, chart) in [(-4., -4.), (4.75, 4.5)] {
            let err = piece(master, chart).unwrap_err();
            assert!(err.to_string().contains("plane seam proof lost exact lift"));
        }
    }
}
