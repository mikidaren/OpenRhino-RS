//! Sew certified planar panels without moving vertices or fitting edges.
//! A full opposite traversal shares one authored straight boundary master.
use super::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

#[path = "session_exact_sheet_frame.rs"]
pub(super) mod frame;

type Result<T> = std::result::Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "sheet boundaries",
        reason: reason.into(),
    }
}

pub(super) fn join(parts: &[&BrepBodyV2], id: BodyId, tol: f64) -> Result<BrepBodyV2> {
    if parts.len() < 2
        || parts.len() > 64
        || parts
            .iter()
            .try_fold(0usize, |sum, b| sum.checked_add(b.edges.len()))
            .is_none_or(|n| n > 2048)
    {
        return Err(invalid("sheet Join exceeds bounded face/edge budget"));
    }
    let normalized = parts
        .iter()
        .map(|b| planar_panel(b, tol))
        .collect::<Result<Vec<_>>>()?;
    let (first, others) = normalized.split_first().unwrap();
    let mut out = first.as_ref().clone();
    out.id = id;
    out.shells[0].id = ShellId("join:shell".into());
    let mut panels = others
        .iter()
        .map(|b| frame::in_frame(b, first.placement))
        .collect::<Result<Vec<_>>>()?;
    while !panels.is_empty() {
        // Selection order is not connectivity. Find a panel sharing a full
        // line edge with the aggregate; each candidate is revalidated with
        // the kernel's manifold and embedded-face tests before accepting it.
        let mut next = None;
        let mut sewing_error = None;
        for (i, b) in panels.iter().enumerate() {
            if !b.edges.iter().any(|e| {
                out.edges.iter().any(|old| match (&e.curve, &old.curve) {
                    (Curve3D::Line { start: a, end: z }, Curve3D::Line { start: x, end: y }) => {
                        (a == x && z == y) || (a == y && z == x)
                    }
                    _ => false,
                })
            }) {
                continue;
            }
            match stitch(&out, b, tol) {
                Ok(joined) => {
                    next = Some((i, joined));
                    break;
                }
                Err(e) => {
                    sewing_error.get_or_insert(e);
                }
            }
        }
        let Some((i, joined)) = next else {
            return Err(sewing_error
                .unwrap_or_else(|| invalid("the sheets do not share a full boundary edge")));
        };
        panels.remove(i);
        out = joined;
    }
    Ok(out)
}
fn chart_unit(v: Vec3) -> Vec3 {
    // Normalizing an exact axis via a reciprocal multiplication can round
    // its sole nonzero coordinate below one, losing an exact chart lift.
    match (v.x, v.y, v.z) {
        (x, 0., 0.) if x.is_finite() && x != 0. => Vec3::unit_x() * x.signum(),
        (0., y, 0.) if y.is_finite() && y != 0. => Vec3::unit_y() * y.signum(),
        (0., 0., z) if z.is_finite() && z != 0. => Vec3::unit_z() * z.signum(),
        _ => v.normalize(),
    }
}

// A positive equal-weight (1,1) convex planar tensor maps its full
// rectangle bijectively onto the four-sided polygon. Only its chart changes:
// every natural trim pulls back to the same full, affine 3-D edge.
fn planar_panel(body: &BrepBodyV2, tol: f64) -> Result<Cow<'_, BrepBodyV2>> {
    let [face] = body.faces.as_slice() else {
        return Err(invalid("select a single bounded face per sheet"));
    };
    let Surface3D::NurbsSurface { surface } = &face.surface else {
        stitchable(body)?;
        return Ok(Cow::Borrowed(body));
    };
    let ([u0, _, _, u1], [v0, _, _, v1]) = (surface.knots_u.as_slice(), surface.knots_v.as_slice())
    else {
        return Err(invalid("requires a full bilinear tensor chart"));
    };
    let (u0, u1, v0, v1) = (*u0, *u1, *v0, *v1);
    let unit_knots = |k: &[f64], lo: f64, hi: f64| {
        lo.is_finite() && hi.is_finite() && lo < hi && k == [lo, lo, hi, hi]
    };
    let [p00, p01, p10, p11] = surface.control_points.as_slice() else {
        return Err(invalid(
            "sheet boundary needs a planar or affine-edged bilinear face",
        ));
    };
    if (
        surface.degree_u,
        surface.degree_v,
        surface.num_u,
        surface.num_v,
    ) != (1, 1, 2, 2)
        || !unit_knots(&surface.knots_u, u0, u1)
        || !unit_knots(&surface.knots_v, v0, v1)
        || face.domain.u != (ParameterRange { min: u0, max: u1 })
        || face.domain.v != (ParameterRange { min: v0, max: v1 })
        || !p00.weight.is_finite()
        || p00.weight <= 0.
        || [p01, p10, p11].iter().any(|p| p.weight != p00.weight)
        || body.edges.len() != 4
        || body.coedges.len() != 4
    {
        return Err(invalid(
            "sheet needs four natural straight edges on a planar face",
        ));
    }
    let p = [p00.pos, p10.pos, p11.pos, p01.pos];
    if !boolean::classify::strict_planar_quad(p)? {
        return Err(invalid(
            "sheet face is warped, folded, or collapsed; planar sewing cannot change it",
        ));
    }
    let origin = p[0];
    let x_axis = chart_unit(p[1] - origin);
    let normal = chart_unit(x_axis.cross(p[3] - origin));
    let y_axis = normal.cross(x_axis);
    let frame = Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    };
    let domain_corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let uv = p.map(|a| {
        let d = a - origin;
        [d.dot(x_axis), d.dot(y_axis)]
    });
    let bounds = |i: usize| ParameterRange {
        min: uv.iter().map(|q| q[i]).fold(f64::INFINITY, f64::min),
        max: uv.iter().map(|q| q[i]).fold(f64::NEG_INFINITY, f64::max),
    };
    let mut panel = body.clone();
    panel.faces[0].surface = Surface3D::Plane { frame };
    panel.faces[0].domain = SurfaceDomain {
        u: bounds(0),
        v: bounds(1),
    };

    for e in &mut panel.edges {
        // A fully clamped, equal-weight degree-one master is affine on
        // its domain, so replacing its normalized chart by LINE is exact.
        if let Curve3D::NurbsCurve { curve } = &e.curve {
            let [a, b] = curve.control_points.as_slice() else {
                return Err(invalid("the common edge is not a full straight master"));
            };
            let (lo, hi) = (e.domain.min, e.domain.max);
            if curve.degree != 1
                || curve.closed
                || a.weight != b.weight
                || !a.weight.is_finite()
                || a.weight <= 0.
                || !unit_knots(&curve.knots, lo, hi)
            {
                return Err(invalid("the common edge is not a full straight master"));
            }
            e.curve = Curve3D::Line {
                start: a.pos,
                end: b.pos,
            };
            e.domain = UNIT;
        }
    }
    let mut sides = BTreeSet::new();
    for c in &mut panel.coedges {
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return Err(invalid(
                "the bilinear sheet does not have natural straight trims",
            ));
        };
        let corner = |q| {
            domain_corners
                .iter()
                .position(|&a| a == q)
                .ok_or_else(|| invalid("the bilinear sheet trim does not meet a natural corner"))
        };
        let (i, j) = (corner(start)?, corner(end)?);
        let edge = panel
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| invalid("the sheet trim has no boundary master"))?;
        let Curve3D::Line { start: a, end: b } = edge.curve else {
            return Err(invalid("the common edge is not a full straight master"));
        };
        let (a, b) = if c.orientation == Orientation::Forward {
            (a, b)
        } else {
            (b, a)
        };
        if (a, b) != (p[i], p[j])
            || !((i + 1) % 4 == j || (j + 1) % 4 == i)
            || !sides.insert((i.min(j), i.max(j)))
            || !domain.min.is_finite()
            || !domain.max.is_finite()
            || domain.min >= domain.max
        {
            return Err(invalid(
                "the trim and full natural boundary master disagree",
            ));
        }
        c.pcurve = PCurve2D::Line {
            start: uv[i],
            end: uv[j],
            domain: UNIT,
        };
    }
    stitchable(&panel)?;
    validate::validate(&panel, tol)?;
    Ok(Cow::Owned(panel))
}

fn stitchable(b: &BrepBodyV2) -> Result<()> {
    if !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Open)
        || !matches!(b.faces.as_slice(),[f] if matches!(f.surface,Surface3D::Plane{..})&&f.inner_loops.is_empty()&&f.outer_loop.is_some())
        || !(3..=256).contains(&b.vertices.len())
        || b.edges.len() != b.vertices.len()
        || b.coedges.len() != b.edges.len()
        || b.loops.len() != 1
        || b.coedges
            .iter()
            .any(|u| u.twin.is_some() || !matches!(u.pcurve, PCurve2D::Line { .. }))
    {
        return Err(invalid(
            "requires bounded, single-face planar sheets with a single straight outer boundary",
        ));
    }
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(invalid("curved sheet seam not certified"));
        };
        if e.domain.min != 0.
            || e.domain.max != 1.
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.start && v.position == start)
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.end && v.position == end)
        {
            return Err(invalid(
                "boundary line endpoints do not match the authored vertices exactly",
            ));
        }
    }
    Ok(())
}
fn stitch(a: &BrepBodyV2, b: &BrepBodyV2, tol: f64) -> Result<BrepBodyV2> {
    let k = a.faces.len();
    let mut out = a.clone();
    let mut verts = BTreeMap::new();
    for (i, v) in b.vertices.iter().enumerate() {
        let id = if let Some(existing) = out.vertices.iter().find(|x| x.position == v.position) {
            existing.id.clone()
        } else {
            let id = VertexId(format!("join:{k}:v:{i}"));
            if out.vertices.iter().any(|r| r.id == id) {
                return Err(invalid("joined vertex ID collision"));
            }
            out.vertices.push(Vertex {
                id: id.clone(),
                position: v.position,
            });
            id
        };
        verts.insert(v.id.clone(), id);
    }
    let mut edges = BTreeMap::new();
    let mut count = 0;
    for (i, e) in b.edges.iter().enumerate() {
        let start = verts
            .get(&e.start)
            .ok_or_else(|| invalid("missing source vertex"))?
            .clone();
        let end = verts
            .get(&e.end)
            .ok_or_else(|| invalid("missing source vertex"))?
            .clone();
        let (id, rev, shared) = if let Some(old) = a
            .edges
            .iter()
            .find(|t| (t.start == start && t.end == end) || (t.start == end && t.end == start))
        {
            count += 1;
            (old.id.clone(), old.start == end, true)
        } else {
            let id = EdgeId(format!("join:{k}:e:{i}"));
            out.edges.push(Edge {
                id: id.clone(),
                start,
                end,
                ..e.clone()
            });
            (id, false, false)
        };
        edges.insert(e.id.clone(), (id, rev, shared));
    }
    if count == 0 {
        return Err(invalid(
            "sheet Join requires a full common edge, not partial overlap",
        ));
    }
    let mut uses = BTreeMap::new();
    for (i, u) in b.coedges.iter().enumerate() {
        let (id, flip, shared) = edges
            .get(&u.edge)
            .ok_or_else(|| invalid("missing source edge"))?;
        let orientation = match (u.orientation, flip) {
            (Orientation::Forward, true) => Orientation::Reversed,
            (Orientation::Reversed, true) => Orientation::Forward,
            (v, _) => v,
        };
        let uid = CoedgeId(format!("join:{k}:c:{i}"));
        let twin = if *shared {
            let old = out
                .coedges
                .iter_mut()
                .find(|c| &c.edge == id)
                .ok_or_else(|| invalid("missing seam use"))?;
            if old.orientation == orientation || old.twin.is_some() {
                return Err(invalid("sheet seam must have opposite traversals"));
            }
            old.twin = Some(uid.clone());
            Some(old.id.clone())
        } else {
            None
        };
        uses.insert(u.id.clone(), uid.clone());
        out.coedges.push(Coedge {
            id: uid,
            edge: id.clone(),
            twin,
            orientation,
            pcurve: u.pcurve.clone(),
        });
    }
    let lid = LoopId(format!("join:{k}:ring"));
    let f = FaceId(format!("join:{k}:face"));
    let coedges = b.loops[0]
        .coedges
        .iter()
        .map(|u| {
            uses.get(u)
                .cloned()
                .ok_or_else(|| invalid("missing sheet use"))
        })
        .collect::<Result<Vec<_>>>()?;
    out.loops.push(Loop {
        id: lid.clone(),
        coedges,
    });
    out.faces.push(Face {
        id: f.clone(),
        outer_loop: Some(lid),
        ..b.faces[0].clone()
    });
    out.shells[0].faces.push(f);
    if out.coedges.iter().all(|c| c.twin.is_some()) {
        out.shells[0].kind = ShellKind::Outer;
    }
    validate::validate(&out, tol)?;
    Ok(out)
}
