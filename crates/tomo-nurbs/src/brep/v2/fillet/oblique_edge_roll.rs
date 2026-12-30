//! A circular roll along an oblique rail of a convex translated quadrilateral.
//! A parallel projection of its normal circle supplies both exact elliptic
//! cap trims, and a single tensor span carries the translated analytic roll.
use super::super::{edit::EditedBody, stable_angle, *};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};

#[path = "oblique_edge_roll_proof.rs"]
mod certificate;
pub(in crate::brep::v2) use certificate::proof;

type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const SQUARE: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
const UV: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
const QK: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const LK: [f64; 4] = [0., 0., 1., 1.];

fn bad(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "oblique line-edge fillet",
        reason: reason.into(),
    }
}

fn unit(d: Vec3) -> R<Vec3> {
    let l = d.length();
    if !l.is_finite() || l == 0. {
        return Err(bad("missing nonzero support direction"));
    }
    Ok(d * (1. / l))
}

fn signed_plane(f: &Face) -> R<(Plane, Vec3)> {
    match f.surface {
        Surface3D::Plane { frame } => Ok((
            frame,
            if f.orientation == Forward {
                frame.normal
            } else {
                -frame.normal
            },
        )),
        _ => Err(bad("requires an authored planar support")),
    }
}

fn ring<'a>(b: &'a BrepBodyV2, f: &Face) -> R<&'a Loop> {
    if !f.inner_loops.is_empty() {
        return Err(bad("requires one finite outer ring"));
    }
    b.loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| bad("missing face ring"))
}

fn co<'a>(b: &'a BrepBodyV2, id: &CoedgeId) -> R<&'a Coedge> {
    b.coedges
        .iter()
        .find(|c| &c.id == id)
        .ok_or_else(|| bad("missing directed use"))
}

fn edge<'a>(b: &'a BrepBodyV2, id: &EdgeId) -> R<&'a Edge> {
    b.edges
        .iter()
        .find(|e| &e.id == id)
        .ok_or_else(|| bad("missing master edge"))
}

fn position(b: &BrepBodyV2, id: &VertexId) -> R<Vec3> {
    b.vertices
        .iter()
        .find(|v| &v.id == id)
        .map(|v| v.position)
        .ok_or_else(|| bad("missing vertex"))
}

fn directed<'a>(b: &'a BrepBodyV2, c: &Coedge) -> R<[&'a VertexId; 2]> {
    let e = edge(b, &c.edge)?;
    Ok(if c.orientation == Forward {
        [&e.start, &e.end]
    } else {
        [&e.end, &e.start]
    })
}

fn twin_face<'a>(b: &'a BrepBodyV2, c: &Coedge) -> R<&'a Face> {
    let q = c
        .twin
        .as_ref()
        .ok_or_else(|| bad("missing reciprocal use"))?;
    let t = co(b, q)?;
    if t.twin.as_ref() != Some(&c.id) || t.edge != c.edge || t.orientation == c.orientation {
        return Err(bad("invalid reciprocal use"));
    }
    let mut faces = b
        .faces
        .iter()
        .filter(|f| ring(b, f).is_ok_and(|r| r.coedges.contains(q)));
    let face = faces
        .next()
        .ok_or_else(|| bad("missing reciprocal owner"))?;
    if faces.next().is_some() {
        return Err(bad("ambiguous reciprocal owner"));
    }
    Ok(face)
}

struct Geometry {
    sharp: Vec3,
    delta: Vec3,
    axis: Vec3,
    radial: [Vec3; 2],
    cap: Vec3,
    cos: f64,
    sin: f64,
}
impl Geometry {
    fn new(sharp: Vec3, delta: Vec3, normals: [Vec3; 2], cap: Vec3) -> R<Self> {
        let axis = unit(delta)?;
        let [a, b] = normals;
        let x = unit(a - axis * a.dot(axis))?;
        let y = unit(b - axis * b.dot(axis))?;
        let sin = x.cross(y).dot(axis);
        let cos = x.dot(y).clamp(-1., 1.);
        if sin <= 0. || cos <= -1. || cap.dot(axis) >= 0. {
            return Err(bad(
                "invalid oriented convex roll or cap transverse direction",
            ));
        }
        Ok(Self {
            sharp,
            delta,
            axis,
            radial: [x, y],
            cap,
            cos,
            sin,
        })
    }
    fn weight(&self) -> f64 {
        ((1. + self.cos) * 0.5).sqrt()
    }
    fn angle(&self) -> f64 {
        stable_angle::atan2(self.sin, self.cos)
    }
    fn project(&self, p: Vec3) -> Vec3 {
        p - self.delta * ((p - self.sharp).dot(self.cap) / self.delta.dot(self.cap))
    }
    fn controls(&self, radius: f64) -> [[ControlPoint; 3]; 2] {
        let [x, y] = self.radial;
        let center = self.sharp - (x + y) * (radius / (1. + self.cos));
        let low = [
            ControlPoint::new(self.project(center + x * radius), 1.),
            ControlPoint::new(self.sharp, self.weight()),
            ControlPoint::new(self.project(center + y * radius), 1.),
        ];
        [
            low,
            low.map(|c| ControlPoint::new(c.pos + self.delta, c.weight)),
        ]
    }
}

fn uv(frame: Plane, p: Vec3) -> [f64; 2] {
    let d = p - frame.origin;
    [d.dot(frame.x_axis), d.dot(frame.y_axis)]
}

fn uline(start: [f64; 2], end: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start,
        end,
        domain: UNIT,
    }
}

fn line_trim(frame: Plane, p: [Vec3; 2]) -> PCurve2D {
    uline(uv(frame, p[0]), uv(frame, p[1]))
}

fn rim_trim(frame: Plane, mut p: [ControlPoint; 3], sense: Orientation) -> PCurve2D {
    if sense == Reversed {
        p.reverse();
    }
    PCurve2D::NurbsCurve {
        degree: 2,
        knots: QK.to_vec(),
        control_points: p
            .into_iter()
            .map(|q| WeightedUv {
                position: uv(frame, q.pos),
                weight: q.weight,
            })
            .collect(),
        domain: UNIT,
    }
}

struct Source<'a> {
    corners: [&'a VertexId; 2],
    caps: [&'a Face; 2],
    sides: [&'a Face; 2],
    old_uses: [&'a Coedge; 2],
    geometry: Geometry,
}

fn source<'a>(b: &'a BrepBodyV2, id: &EdgeId, t: f64) -> R<Option<Source<'a>>> {
    if b.faces.len() != 6
        || b.edges.len() != 12
        || b.vertices.len() != 8
        || b.faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }) || e.domain != UNIT)
        || !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
    {
        return Ok(None);
    }
    let e = edge(b, id)?;
    let corners = [&e.start, &e.end];
    let [start, end] = [position(b, corners[0])?, position(b, corners[1])?];
    let delta = end - start;
    let incident = |v: &VertexId, f: &Face| -> R<bool> {
        for c in &ring(b, f)?.coedges {
            if directed(b, co(b, c)?)?.contains(&v) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let mut caps = [None; 2];
    let mut sides = Vec::new();
    for f in &b.faces {
        let (lo, hi) = (incident(corners[0], f)?, incident(corners[1], f)?);
        if lo && hi {
            let use_ = ring(b, f)?
                .coedges
                .iter()
                .find_map(|id| co(b, id).ok().filter(|c| c.edge == e.id))
                .ok_or_else(|| bad("line rail does not own both incident supports"))?;
            sides.push((f, use_, signed_plane(f)?.1));
        } else if lo || hi {
            if caps[usize::from(hi)].replace(f).is_some() {
                return Ok(None);
            }
        }
    }
    let ([Some(lo), Some(hi)], [first, second]) = (caps, sides.as_slice()) else {
        return Ok(None);
    };
    let (mut f, mut fc, mut x) = *first;
    let (mut g, mut gc, mut y) = *second;
    let low = signed_plane(lo)?.1;
    let high = signed_plane(hi)?.1;
    if low.cross(delta).length() <= t || (low + high).length() * delta.length() > t {
        return Ok(None);
    }
    if x.cross(y).dot(delta) < 0. {
        std::mem::swap(&mut f, &mut g);
        std::mem::swap(&mut fc, &mut gc);
        std::mem::swap(&mut x, &mut y);
    }
    validate::validate(b, t)?;
    let geometry = Geometry::new(start, delta, [x, y], low)?;
    if geometry.radial[0]
        .distance(x)
        .max(geometry.radial[1].distance(y))
        * delta.length()
        > t
    {
        return Err(bad(
            "support normals are not transverse to the selected rail",
        ));
    }
    Ok(Some(Source {
        corners,
        caps: [lo, hi],
        sides: [f, g],
        old_uses: [fc, gc],
        geometry,
    }))
}

fn insert_roll(
    source: &BrepBodyV2,
    selected: &EdgeId,
    f_id: FaceId,
    s: Source<'_>,
    radius: f64,
    t: f64,
) -> R<BrepBodyV2> {
    if !radius.is_finite()
        || radius <= t
        || f_id.0.trim().is_empty()
        || source.faces.iter().any(|f| f.id == f_id)
    {
        return Err(bad(
            "positive radius and a fresh face identity are required",
        ));
    }
    let controls = s.geometry.controls(radius);
    let name = |group: &str, j: usize| format!("{}/{group}/{j}", f_id.0);
    let vertices: [[VertexId; 2]; 2] =
        std::array::from_fn(|j| std::array::from_fn(|k| VertexId(name("tangent", j * 2 + k))));
    let rims = [0, 1].map(|j| EdgeId(name("elliptic-rim", j)));
    let rails = [0, 1].map(|k| EdgeId(name("tangent-rail", k)));
    let ring_roll = LoopId(name("roll-loop", 0));
    let roll_uses = [0, 1, 2, 3].map(|j| CoedgeId(name("roll-use", j)));
    let others = [0, 1, 2, 3].map(|j| CoedgeId(name("owner-use", j)));
    let slots = [
        rims[0].clone(),
        rails[1].clone(),
        rims[1].clone(),
        rails[0].clone(),
    ];
    if vertices
        .iter()
        .flatten()
        .any(|id| source.vertices.iter().any(|v| &v.id == id))
        || slots
            .iter()
            .any(|id| source.edges.iter().any(|e| &e.id == id))
        || roll_uses
            .iter()
            .chain(&others)
            .any(|id| source.coedges.iter().any(|c| &c.id == id))
        || source.loops.iter().any(|l| l.id == ring_roll)
    {
        return Err(bad("new roll identities conflict with original topology"));
    }
    let mut b = source.clone();
    let mut shorten = BTreeSet::new();
    for j in 0..2 {
        for k in 0..2 {
            let p = controls[j][2 * k].pos;
            let side = s.sides[k];
            let mut candidates = Vec::new();
            for cid in &ring(source, s.caps[j])?.coedges {
                let u = co(source, cid)?;
                if twin_face(source, u)?.id == side.id
                    && directed(source, u)?.contains(&s.corners[j])
                {
                    candidates.push(&u.edge);
                }
            }
            let [id] = candidates.as_slice() else {
                return Err(bad("cap/rail owner lacks a unique adjacent source edge"));
            };
            let e = b
                .edges
                .iter_mut()
                .find(|e| &e.id == *id)
                .ok_or_else(|| bad("missing adjacent edge"))?;
            let other = if &e.start == s.corners[j] {
                &e.end
            } else {
                &e.start
            };
            let q = position(source, other)?;
            let c = position(source, s.corners[j])?;
            let d = q - c;
            let w = (p - c).dot(d) / d.dot(d);
            if !(0. < w && w < 1.) || p.distance(c + d * w) > t / 16. || p.distance(q) <= t {
                return Err(bad("true tangent point reaches an unrelated rail"));
            }
            if &e.start == s.corners[j] {
                e.start = vertices[j][k].clone();
                e.curve = Curve3D::Line { start: p, end: q };
            } else {
                e.end = vertices[j][k].clone();
                e.curve = Curve3D::Line { start: q, end: p };
            }
            shorten.insert(e.id.clone());
            b.vertices.push(Vertex {
                id: vertices[j][k].clone(),
                position: p,
            });
        }
        let curve = NurbsCurve::new(2, QK.to_vec(), controls[j].to_vec(), false)?;
        b.edges.push(Edge {
            id: rims[j].clone(),
            start: vertices[j][0].clone(),
            end: vertices[j][1].clone(),
            curve: Curve3D::NurbsCurve { curve },
            domain: UNIT,
        });
    }
    for k in 0..2 {
        b.edges.push(Edge {
            id: rails[k].clone(),
            start: vertices[0][k].clone(),
            end: vertices[1][k].clone(),
            curve: Curve3D::Line {
                start: controls[0][2 * k].pos,
                end: controls[1][2 * k].pos,
            },
            domain: UNIT,
        });
    }
    b.edges.retain(|e| &e.id != selected);
    b.vertices.retain(|v| !s.corners.contains(&&v.id));
    b.coedges.retain(|c| &c.edge != selected);
    for j in 0..2 {
        let fs = s.caps[j];
        let cid = ring(source, fs)?.id.clone();
        let jslot = j * 2;
        let sense = if j == 0 { Reversed } else { Forward };
        let target = &vertices[j][if j == 0 { 0 } else { 1 }];
        let previous = &vertices[j][if j == 0 { 1 } else { 0 }];
        let cap_loop = ring(&b, fs)?;
        let at = cap_loop
            .coedges
            .iter()
            .position(|c| {
                co(&b, c)
                    .and_then(|c| directed(&b, c))
                    .is_ok_and(|p| p[0] == target)
            })
            .ok_or_else(|| bad("missing cap exit tangent"))?;
        let prev = &cap_loop.coedges[(at + cap_loop.coedges.len() - 1) % cap_loop.coedges.len()];
        if directed(&b, co(&b, prev)?)?[1] != previous {
            return Err(bad("tangent rim would not join the actual cap boundary"));
        }
        b.loops
            .iter_mut()
            .find(|l| l.id == cid)
            .unwrap()
            .coedges
            .insert(at, others[jslot].clone());
        b.coedges.push(Coedge {
            id: others[jslot].clone(),
            edge: rims[j].clone(),
            twin: Some(roll_uses[jslot].clone()),
            orientation: sense,
            pcurve: rim_trim(signed_plane(fs)?.0, controls[j], sense),
        });
    }
    for k in 0..2 {
        let side = s.sides[k];
        let which = if k == 0 { 3 } else { 1 };
        let sense = if k == 0 { Forward } else { Reversed };
        if s.old_uses[k].orientation != sense {
            return Err(bad("side owners disagree with the outward roll ordering"));
        }
        let lid = ring(source, side)?.id.clone();
        let l = b.loops.iter_mut().find(|l| l.id == lid).unwrap();
        let pos = l
            .coedges
            .iter()
            .position(|id| id == &s.old_uses[k].id)
            .unwrap();
        l.coedges[pos] = others[which].clone();
        let mut p = [controls[0][2 * k].pos, controls[1][2 * k].pos];
        if sense == Reversed {
            p.reverse();
        }
        b.coedges.push(Coedge {
            id: others[which].clone(),
            edge: rails[k].clone(),
            twin: Some(roll_uses[which].clone()),
            orientation: sense,
            pcurve: line_trim(signed_plane(side)?.0, p),
        });
    }
    let mut trims = BTreeMap::new();
    for f in s.caps.into_iter().chain(s.sides) {
        let frame = signed_plane(f)?.0;
        for id in &ring(&b, f)?.coedges {
            let c = co(&b, id)?;
            if !shorten.contains(&c.edge) {
                continue;
            }
            let [a, z] = directed(&b, c)?;
            trims.insert(
                id.clone(),
                line_trim(frame, [position(&b, a)?, position(&b, z)?]),
            );
        }
    }
    for co in &mut b.coedges {
        if let Some(p) = trims.remove(&co.id) {
            co.pcurve = p;
        }
    }
    let poles = (0..3)
        .flat_map(|k| [controls[0][k], controls[1][k]])
        .collect();
    let surface = NurbsSurface::new(2, 1, QK.to_vec(), LK.to_vec(), 3, 2, poles)?;
    b.faces.push(Face {
        id: f_id.clone(),
        surface: Surface3D::NurbsSurface { surface },
        domain: SQUARE,
        orientation: Forward,
        outer_loop: Some(ring_roll.clone()),
        inner_loops: vec![],
    });
    b.shells[0].faces.push(f_id);
    b.loops.push(Loop {
        id: ring_roll,
        coedges: roll_uses.to_vec(),
    });
    for i in 0..4 {
        b.coedges.push(Coedge {
            id: roll_uses[i].clone(),
            edge: slots[i].clone(),
            twin: Some(others[i].clone()),
            orientation: if i < 2 { Forward } else { Reversed },
            pcurve: uline(UV[i], UV[(i + 1) % 4]),
        });
    }
    proof(&b, t).ok_or_else(|| bad("missing the authored elliptic roll proof"))??;
    Ok(b)
}

pub(super) fn try_roll(
    body: &BrepBodyV2,
    edge: &EdgeId,
    radius: f64,
    face: FaceId,
    t: f64,
) -> Option<R<EditedBody>> {
    let s = match source(body, edge, t) {
        Ok(None) => return None,
        Ok(Some(s)) => s,
        Err(e) => return Some(Err(e)),
    };
    Some(insert_roll(body, edge, face, s, radius, t).map(|edited| {
        let evolution = super::edge_chamfer::lineage(body, &edited);
        EditedBody {
            body: edited,
            evolution,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };

    #[test]
    fn slanted_rail_uses_two_true_projected_ellipses_and_native_preview() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/fillet-slanted-extrusion-elliptic-caps.json"
        )))
        .unwrap();
        let inputs: Vec<KernelCommandV2> =
            serde_json::from_value(fixture["commands"].clone()).unwrap();
        let mut s = KernelSessionV2::new("oblique-roll-true-caps").unwrap();
        let entity = EntityIdV2("member".into());
        s.execute(inputs[0].clone()).unwrap();
        let stock = s.body(&entity).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let KernelOutputV2::Preview { lease, .. } = s
            .execute(KernelCommandV2::Preview {
                owner: "true-oblique-roll".into(),
                base_revision: revision,
                edit: Box::new(inputs[1].clone()),
            })
            .unwrap()
            .output
        else {
            panic!("missing true native roll preview")
        };
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let b = s
            .preview_entity(&lease, &entity)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        assert_eq!(
            (b.vertices.len(), b.edges.len(), b.faces.len()),
            (10, 15, 7)
        );
        assert!(stock.faces.iter().all(|f| b
            .faces
            .iter()
            .any(|g| f.id == g.id && f.surface == g.surface)));
        assert_eq!(
            b.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
                .count(),
            2
        );
        let mut forged = b.clone();
        let e = forged
            .edges
            .iter_mut()
            .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            .unwrap();
        let Curve3D::NurbsCurve { curve } = &mut e.curve else {
            unreachable!()
        };
        curve.control_points[1].pos.y += 0.005;
        assert!(proof(&forged, 1e-9).unwrap().is_err());
        assert!(validate::validate(&forged, 1e-9).is_err());
        let view = super::super::super::tessellate::tessellate(&b, 0.002).unwrap();
        assert_eq!(
            view.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            b.faces.iter().map(|f| &f.id).collect()
        );
        assert_eq!(
            view.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            b.edges.iter().map(|e| &e.id).collect()
        );
        let mass = measure::measure(&b).unwrap();
        let expected = &fixture["expected"];
        assert!((mass.volume - expected["volume"].as_f64().unwrap()).abs() < 1e-9);
        assert!((mass.area - expected["area"].as_f64().unwrap()).abs() < 1e-9);
        assert!(
            mass.centroid
                .distance(serde_json::from_value(expected["centroid"].clone()).unwrap())
                < 1e-9
        );
        s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        let bytes = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-oblique-roll", &bytes).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &b);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &stock);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&entity).unwrap(), &b);
    }
}
