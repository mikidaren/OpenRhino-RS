//! Bounded, open cylinder panels. Both native meridians and both circular
//! arcs remain independent boundary edges. The parameter chart never wraps.
use super::*;
use crate::brep::v2::{
    BodyId, BrepBodyV2, BrepSchemaV2, Coedge, CoedgeId, Edge, EdgeId, Face, FaceId, Loop, LoopId,
    Orientation, Shell, ShellId, ShellKind, Vertex, VertexId,
};

const ANGLES: [f64; 5] = [0., FRAC_PI_2, PI, PI + FRAC_PI_2, TAU];
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn chart_angle(x: f64) -> Result<usize> {
    ANGLES.iter().position(|&a| x == a).ok_or_else(|| {
        unsupported("finite cylinder endpoints must have exact nonwrapping cardinal angles")
    })
}

fn point(f: CylFrame, r: Dy, k: usize, z: f64) -> Result<Vec3> {
    let sign = match k % 4 {
        0 | 1 => 1,
        _ => -1,
    };
    let mut q = [Dy::ZERO, Dy::ZERO, Dy::read(z)?];
    q[k % 2] = r.mul(Dy(sign, 0))?;
    let mut out = [0.; 3];
    for i in 0..3 {
        let a = f.frame[i];
        out[a] = f.origin[a].add(q[i].mul(Dy(f.signs[i], 0))?)?.binary64()?;
    }
    Ok(Vec3::new(out[0], out[1], out[2]))
}

/// Materializes only the indicated owned chart. Persistent names belong to
/// the caller's new body. Replacing a document or creating a solid is not part
/// of this operation. Out-of-range and unrepresentable geometry is rejected.
pub fn open_panel(
    id: BodyId,
    placement: RigidPlacement,
    s: &Surface3D,
    d: SurfaceDomain,
    t: f64,
) -> Result<BrepBodyV2> {
    if id.0.is_empty() || !t.is_finite() || t <= 0. || !ordered(d.u) || !ordered(d.v) {
        return Err(unsupported(
            "finite cylinder requires a named body and ordered finite domains",
        ));
    }
    let Surface3D::Cylinder { frame, radius } = *s else {
        return Err(unsupported("expected analytic cylinder"));
    };
    let (k, l) = (chart_angle(d.u.min)?, chart_angle(d.u.max)?);
    if l <= k || l - k > 2 || !radius.is_finite() || radius <= t || d.v.max - d.v.min <= t {
        return Err(unsupported(
            "panel must be a regular positive finite sector of at most one half-turn",
        ));
    }
    let f = CylFrame::new(frame)?;
    let r = Dy::read(radius)?;
    let xy = [
        [d.u.min, d.v.min],
        [d.u.max, d.v.min],
        [d.u.max, d.v.max],
        [d.u.min, d.v.max],
    ];
    let mut vs = Vec::new();
    for (i, c) in [k, l, l, k].into_iter().enumerate() {
        vs.push(Vertex {
            id: VertexId(format!("v{i}")),
            position: point(f, r, c, xy[i][1])?,
        });
    }
    let center = |z| -> Result<Plane> {
        Ok(Plane {
            origin: point(f, Dy::ZERO, 0, z)?,
            ..frame
        })
    };
    let mut es = Vec::new();
    let mut cs = Vec::new();
    for (i, (a, b)) in [(0, 1), (1, 2), (3, 2), (0, 3)].into_iter().enumerate() {
        let (curve, domain) = if i % 2 == 0 {
            (
                Curve3D::Arc {
                    frame: center(xy[a][1])?,
                    radius,
                    angles: d.u,
                },
                d.u,
            )
        } else {
            (
                Curve3D::Line {
                    start: vs[a].position,
                    end: vs[b].position,
                },
                UNIT,
            )
        };
        let eid = EdgeId(format!("e{i}"));
        es.push(Edge {
            id: eid.clone(),
            start: vs[a].id.clone(),
            end: vs[b].id.clone(),
            curve,
            domain,
        });
        cs.push(Coedge {
            id: CoedgeId(format!("c{i}")),
            edge: eid,
            twin: None,
            orientation: if i < 2 {
                Orientation::Forward
            } else {
                Orientation::Reversed
            },
            pcurve: PCurve2D::Line {
                start: xy[i],
                end: xy[(i + 1) % 4],
                domain: UNIT,
            },
        });
    }
    let face = FaceId("f".into());
    let ring = LoopId("l".into());
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId("s".into()),
            kind: ShellKind::Open,
            faces: vec![face.clone()],
        }],
        faces: vec![Face {
            id: face,
            surface: s.clone(),
            orientation: Orientation::Forward,
            domain: d,
            outer_loop: Some(ring.clone()),
            inner_loops: vec![],
        }],
        loops: vec![Loop {
            id: ring,
            coedges: cs.iter().map(|c| c.id.clone()).collect(),
        }],
        coedges: cs,
        edges: es,
        vertices: vs,
    };
    crate::brep::v2::validate::validate(&body, t)?;
    Ok(body)
}
#[cfg(test)]
#[path = "finite_cylinder_panel_tests.rs"]
mod tests;

/// Intersect first, then construct both restrictions. A caller cannot supply a
/// forged section or splice an axial rail from another cutter. Failure returns
/// no partial pair. No solid, Boolean volume, or rational cap is implied.
pub fn split_open_cylinder(
    ids: [BodyId; 2],
    placement: RigidPlacement,
    tensor: &crate::NurbsSurface,
    support: &Surface3D,
    domain: SurfaceDomain,
    gen: CardinalGenerator,
    t: f64,
) -> Result<(MixedCylinderSection, [BrepBodyV2; 2])> {
    if ids[0] == ids[1] {
        return Err(unsupported(
            "split cylinder requires distinct result body identifiers",
        ));
    }
    let section = intersect_nurbs_cylinder_axial(tensor, support, domain, gen)?;
    let a = gen.chart().2;
    let [first, second] = ids;
    let l = open_panel(
        first,
        placement,
        support,
        SurfaceDomain {
            u: ParameterRange {
                min: domain.u.min,
                max: a,
            },
            ..domain
        },
        t,
    )?;
    let h = open_panel(
        second,
        placement,
        support,
        SurfaceDomain {
            u: ParameterRange {
                min: a,
                max: domain.u.max,
            },
            ..domain
        },
        t,
    )?;
    let (
        Curve3D::Line { start: p, end: q },
        Curve3D::Line { start: a, end: b },
        Curve3D::Line { start: c, end: d },
    ) = (&section.master, &l.edges[1].curve, &h.edges[3].curve)
    else {
        return Err(unsupported("missing natural cylinder seam master"));
    };
    if a != c || b != d || !((p == a && q == b) || (p == b && q == a)) {
        return Err(unsupported(
            "SSI master and both cylinder chart edges must coincide exactly",
        ));
    }
    Ok((section, [l, h]))
}
