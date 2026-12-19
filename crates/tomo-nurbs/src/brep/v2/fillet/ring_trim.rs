//! Normal-plane/cylinder circular edge surgery. Ownership, not edge labels or
//! table order, identifies the tangent parallels and periodic seam.
use crate::brep::v2::{edit::EditedBody, *};
use std::f64::consts::TAU;
use tomo_geom::Plane;
const U: ParameterRange = ParameterRange { min: 0., max: 1. };
const TURN: ParameterRange = ParameterRange { min: 0., max: TAU };
type Result<T> = std::result::Result<T, BrepV2Error>;
fn no(s: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "circular_edge_trim",
        reason: s.into(),
    }
}
fn owner<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<&'a Loop> {
    let id = f.outer_loop.as_ref()?;
    b.loops.iter().find(|r| &r.id == id)
}
// TwoSum recovers the exact rounding residual of one binary64 addition. Limit
// each radial/axial tangent setback to a dedicated 1/128 share of tolerance;
// the final surface charts, welded rail IDs and exact STEP equality remain
// independently certified. Decimal architectural sizes need not be dyadic.
fn certified_sum(a: f64, b: f64, tolerance: f64) -> Result<f64> {
    let s = a + b;
    let v = s - a;
    let residual = (a - (s - v)) + (b - v);
    if s.is_finite() && residual.is_finite() && residual.abs() <= tolerance / 128. {
        Ok(s)
    } else {
        Err(no("tangent offset exceeds its certified rounding budget"))
    }
}
pub(super) struct RingTrim {
    pub frame: Plane,
    pub radius: f64,
    pub cap_z: f64,
    pub wall_z: f64,
    pub cap_radius: f64,
    pub top: bool,
    wall: FaceId,
    cap: FaceId,
    edge: EdgeId,
    wall_use: CoedgeId,
    cap_use: CoedgeId,
    seam: EdgeId,
    anchor: VertexId,
}
pub(super) fn ring_trim(
    b: &BrepBodyV2,
    edge: &EdgeId,
    setback: f64,
    new_face: &FaceId,
    t: f64,
) -> Result<RingTrim> {
    validate::validate(b, t)?;
    if !setback.is_finite() || setback <= t {
        return Err(no("setback is not above tolerance"));
    }
    if b.faces.iter().any(|f| f.id == *new_face) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Face(new_face.clone())));
    }
    let e = b
        .edges
        .iter()
        .find(|e| &e.id == edge)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
    let Curve3D::Circle {
        frame: ef,
        radius: r,
    } = e.curve
    else {
        return Err(no("requires a circular master"));
    };
    let mut incident = b.faces.iter().flat_map(|f| {
        owner(b, f).into_iter().flat_map(move |l| {
            l.coedges
                .iter()
                .filter_map(move |id| b.coedges.iter().find(|c| c.id == *id && &c.edge == edge))
                .map(move |c| (f, c))
        })
    });
    let a = incident
        .next()
        .ok_or_else(|| no("missing circular edge owner"))?;
    let z = incident
        .next()
        .ok_or_else(|| no("missing second circular edge owner"))?;
    let ((wall, wc), (cap, cc)) = if matches!(a.0.surface, Surface3D::Cylinder { .. }) {
        (a, z)
    } else {
        (z, a)
    };
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        return Err(no("requires a cylindrical side"));
    };
    let Surface3D::Plane { frame: cf } = cap.surface else {
        return Err(no("requires an adjacent planar disk"));
    };
    let top = cap.orientation == Orientation::Forward;
    let cap_z = if top {
        wall.domain.v.max
    } else {
        wall.domain.v.min
    };
    if incident.next().is_some()
        || wall.orientation != Orientation::Forward
        || e.start != e.end
        || radius != r
        || e.domain != TURN
        || wall.domain.u != TURN
        || !cap.inner_loops.is_empty()
        || !wall.inner_loops.is_empty()
        || owner(b, cap).is_none_or(|l| l.coedges.len() != 1)
        || cf != ef
        || ef
            != (Plane {
                origin: frame.origin + frame.normal * cap_z,
                ..frame
            })
        || cc.orientation != cap.orientation
        || wc.orientation == cc.orientation
        || cc.pcurve
            != (PCurve2D::Arc {
                center: [0., 0.],
                radius,
                angles: TURN,
                reversed: !top,
            })
    {
        return Err(no(
            "circular edge and normal disk do not have a certified common chart",
        ));
    }
    let cap_radius = certified_sum(radius, -setback, t)?;
    let wall_z = certified_sum(cap_z, if top { -setback } else { setback }, t)?;
    if cap_radius <= t
        || (if top {
            wall_z - wall.domain.v.min
        } else {
            wall.domain.v.max - wall_z
        }) <= t
    {
        return Err(no("setback collapses an adjacent face"));
    }
    let wl = owner(b, wall).ok_or_else(|| no("no wall boundary"))?;
    let seams: Vec<_> = b
        .edges
        .iter()
        .filter(|x| {
            matches!(x.curve, Curve3D::Line { .. })
                && b.coedges
                    .iter()
                    .filter(|c| c.edge == x.id && wl.coedges.contains(&c.id))
                    .count()
                    == 2
        })
        .collect();
    let [seam] = seams.as_slice() else {
        return Err(no("missing paired cylinder seam"));
    };
    if (top && e.start != seam.end) || (!top && e.start != seam.start) {
        return Err(no("noncanonical seam anchor"));
    }
    Ok(RingTrim {
        frame,
        radius,
        cap_z,
        wall_z,
        cap_radius,
        top,
        wall: wall.id.clone(),
        cap: cap.id.clone(),
        edge: edge.clone(),
        wall_use: wc.id.clone(),
        cap_use: cc.id.clone(),
        seam: seam.id.clone(),
        anchor: e.start.clone(),
    })
}
impl RingTrim {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sew(
        self,
        b: &BrepBodyV2,
        id: FaceId,
        surface: Surface3D,
        v: ParameterRange,
        meridian: Curve3D,
        span: ParameterRange,
        t: f64,
    ) -> Result<EditedBody> {
        let mut a = b.clone();
        let base = &id.0;
        let name = |suffix: &str| format!("{base}/{suffix}");
        let cw = EdgeId(name("wall-tangent"));
        let cp = EdgeId(name("cap-tangent"));
        let mer = EdgeId(name("meridian"));
        let vw = VertexId(name("wall-anchor"));
        let vp = VertexId(name("cap-anchor"));
        let loop_id = LoopId(name("boundary"));
        let cs: [CoedgeId; 4] = std::array::from_fn(|i| CoedgeId(name(&format!("trim-{i}"))));
        if b.loops.iter().any(|x| x.id == loop_id)
            || b.coedges.iter().any(|x| cs.contains(&x.id))
            || b.edges.iter().any(|x| [&cw, &cp, &mer].contains(&&x.id))
            || b.vertices.iter().any(|x| x.id == vw || x.id == vp)
        {
            return Err(no("derived topology ID is already in use"));
        }
        let wf = Plane {
            origin: self.frame.origin + self.frame.normal * self.wall_z,
            ..self.frame
        };
        let pf = Plane {
            origin: self.frame.origin + self.frame.normal * self.cap_z,
            ..self.frame
        };
        let pw = wf.origin + wf.x_axis * self.radius;
        let pp = pf.origin + pf.x_axis * self.cap_radius;
        let wall_i = a
            .faces
            .iter()
            .position(|f| f.id == self.wall)
            .ok_or_else(|| no("wall ownership changed"))?;
        let cap_i = a
            .faces
            .iter()
            .position(|f| f.id == self.cap)
            .ok_or_else(|| no("disk ownership changed"))?;
        let wall = &mut a.faces[wall_i];
        if self.top {
            wall.domain.v.max = self.wall_z
        } else {
            wall.domain.v.min = self.wall_z
        }
        let wr = owner(b, wall).ok_or_else(|| no("wall lost loop"))?;
        for c in &mut a.coedges {
            if wr.coedges.contains(&c.id) {
                let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                    return Err(no("nonlinear cylinder trim"));
                };
                for p in [start, end] {
                    if p[1] == self.cap_z {
                        p[1] = self.wall_z
                    }
                }
                if c.id == self.wall_use {
                    c.edge = cw.clone();
                    c.twin = Some(cs[if self.top { 0 } else { 2 }].clone());
                }
            } else if c.id == self.cap_use {
                c.edge = cp.clone();
                c.twin = Some(cs[if self.top { 2 } else { 0 }].clone());
                c.pcurve = PCurve2D::Arc {
                    center: [0., 0.],
                    radius: self.cap_radius,
                    angles: TURN,
                    reversed: !self.top,
                };
            }
        }
        let dr = ParameterRange {
            min: -self.cap_radius,
            max: self.cap_radius,
        };
        a.faces[cap_i].domain = SurfaceDomain { u: dr, v: dr };
        a.vertices.retain(|x| x.id != self.anchor);
        a.vertices.extend([
            Vertex {
                id: vw.clone(),
                position: pw,
            },
            Vertex {
                id: vp.clone(),
                position: pp,
            },
        ]);
        a.edges.retain(|x| x.id != self.edge);
        let seam = a
            .edges
            .iter_mut()
            .find(|x| x.id == self.seam)
            .ok_or_else(|| no("lost master seam"))?;
        let Curve3D::Line { start, end } = &mut seam.curve else {
            return Err(no("invalid cylinder seam"));
        };
        if self.top {
            *end = pw;
            seam.end = vw.clone()
        } else {
            *start = pw;
            seam.start = vw.clone()
        }
        let (vb, vt, eb, et, cb, ct) = if self.top {
            (&vw, &vp, &cw, &cp, &self.wall_use, &self.cap_use)
        } else {
            (&vp, &vw, &cp, &cw, &self.cap_use, &self.wall_use)
        };
        a.edges.extend([
            Edge {
                id: cw.clone(),
                start: vw.clone(),
                end: vw.clone(),
                curve: Curve3D::Circle {
                    frame: wf,
                    radius: self.radius,
                },
                domain: TURN,
            },
            Edge {
                id: cp.clone(),
                start: vp.clone(),
                end: vp.clone(),
                curve: Curve3D::Circle {
                    frame: pf,
                    radius: self.cap_radius,
                },
                domain: TURN,
            },
            Edge {
                id: mer.clone(),
                start: vb.clone(),
                end: vt.clone(),
                curve: meridian,
                domain: span,
            },
        ]);
        let flipped = matches!(surface,Surface3D::Cone{apex_frame,..} if apex_frame.normal == -self.frame.normal);
        let uv = if flipped {
            [[TAU, v.max], [0., v.max], [0., v.min], [TAU, v.min]]
        } else {
            [[0., v.min], [TAU, v.min], [TAU, v.max], [0., v.max]]
        };
        for (i, (e, tw, orientation)) in [
            (eb, cb, Orientation::Forward),
            (&mer, &cs[3], Orientation::Forward),
            (et, ct, Orientation::Reversed),
            (&mer, &cs[1], Orientation::Reversed),
        ]
        .into_iter()
        .enumerate()
        {
            a.coedges.push(Coedge {
                id: cs[i].clone(),
                edge: e.clone(),
                twin: Some(tw.clone()),
                orientation,
                pcurve: PCurve2D::Line {
                    start: uv[i],
                    end: uv[(i + 1) % 4],
                    domain: U,
                },
            })
        }
        a.loops.push(Loop {
            id: loop_id.clone(),
            coedges: cs.into_iter().collect(),
        });
        for sh in &mut a.shells {
            if sh.faces.contains(&self.wall) {
                sh.faces.push(id.clone())
            }
        }
        a.faces.push(Face {
            id: id.clone(),
            surface,
            domain: SurfaceDomain { u: TURN, v },
            orientation: Orientation::Forward,
            outer_loop: Some(loop_id),
            inner_loops: vec![],
        });
        validate::validate(&a, t)?;
        let evolution = super::edge_chamfer::lineage(b, &a);
        Ok(EditedBody { body: a, evolution })
    }
}
