//! A single finite oblique cross-cut of a certified cylinder. The
//! four rational tensor charts carry the actual cylinder support with
//! a natural lower and upper boundary; no fitted angular chart is used.
use super::super::{
    primitives::Builder, BodyId, BrepBodyV2, BrepV2Error, CoedgeId, Curve3D, EdgeId, Face, FaceId,
    LoopId, MergedTopology, Orientation, PCurve2D, ParameterRange, PreservedTopology,
    RigidPlacement, SplitTopology, Surface3D, SurfaceDomain, TopologyId, TopologyRef, VertexId,
    WeightedUv,
};
use super::{
    classify::CertifiedSolid,
    ops::{finish_with_splits, unused_prefix, BooleanResultV2},
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};

#[path = "oblique_cylinder_proof.rs"]
mod representation;
pub(in crate::brep::v2) use representation::{candidate, proof, Proof};

type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const K: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const K_LINEAR: [f64; 4] = [0., 0., 1., 1.];
pub(super) const WEIGHTS: [f64; 3] = [1., 1., 2.];

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "oblique cylinder Boolean",
        reason: reason.into(),
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Graph {
    pub z: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Graph {
    pub(super) fn from_plane(frame: Plane) -> Option<Self> {
        let n = frame.x_axis.cross(frame.y_axis);
        let dx = -n.x / n.z;
        let dy = -n.y / n.z;
        let z = (-dx).mul_add(
            frame.origin.x,
            (-dy).mul_add(frame.origin.y, frame.origin.z),
        );
        [z, dx, dy]
            .iter()
            .all(|p| p.is_finite())
            .then_some(Self { z, dx, dy })
    }

    pub(super) fn at(self, [x, y]: [f64; 2]) -> Vec3 {
        Vec3::new(x, y, self.dx.mul_add(x, self.dy.mul_add(y, self.z)))
    }
}

fn line(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}

pub(super) fn template(
    id: BodyId,
    placement: RigidPlacement,
    radius: f64,
    zlow: Graph,
    zhigh: Graph,
    cap_frames: [Plane; 2],
) -> R<BrepBodyV2> {
    // The rational quadrant law is ((1-t²),2t)/(1+t²) on [0,1].
    // Its Bernstein points are a, a+b, b with weights 1, 1, 2.
    // Applying either affine height graph to those *same* poles gives
    // the true horizontal or elliptic rim, not a conic approximant.
    let directions = [[radius, 0.], [0., radius], [-radius, 0.], [0., -radius]];
    let graphs = [zlow, zhigh];
    let mut b = Builder::new(id, placement)?;
    for g in graphs {
        for p in directions {
            b.vertex(g.at(p));
        }
    }

    let mut nets = [[[Vec3::zero(); 3]; 4]; 2];
    for (s, g) in graphs.into_iter().enumerate() {
        for i in 0..4 {
            let a = directions[i];
            let j = (i + 1) % 4;
            let z = directions[j];
            let controls = [g.at(a), g.at([a[0] + z[0], a[1] + z[1]]), g.at(z)];
            nets[s][i] = controls;
            let curve = NurbsCurve::new(
                2,
                K.to_vec(),
                controls
                    .into_iter()
                    .zip(WEIGHTS)
                    .map(|(p, w)| ControlPoint::new(p, w))
                    .collect(),
                false,
            )?;
            b.edge(s * 4 + i, s * 4 + j, Curve3D::NurbsCurve { curve }, UNIT);
        }
    }
    for i in 0..4 {
        b.line(i, i + 4);
    }
    for i in 0..4 {
        let poles = WEIGHTS
            .into_iter()
            .enumerate()
            .flat_map(|(k, w)| {
                [
                    ControlPoint::new(nets[0][i][k], w),
                    ControlPoint::new(nets[1][i][k], w),
                ]
            })
            .collect();
        let surface = NurbsSurface::new(2, 1, K.to_vec(), K_LINEAR.to_vec(), 3, 2, poles)?;
        b.face(
            Surface3D::NurbsSurface { surface },
            SurfaceDomain { u: UNIT, v: UNIT },
            Forward,
            [
                (i, Forward, line([0., 0.], [1., 0.])),
                (8 + (i + 1) % 4, Forward, line([1., 0.], [1., 1.])),
                (i + 4, Reversed, line([1., 1.], [0., 1.])),
                (i + 8, Reversed, line([0., 1.], [0., 0.])),
            ],
        );
    }
    for (s, frame) in cap_frames.into_iter().enumerate() {
        let lower = s == 0;
        let sense = if (frame.normal.z < 0.) == lower {
            Forward
        } else {
            Reversed
        };
        let orient = if lower { Reversed } else { Forward };
        let order = if lower { [3, 2, 1, 0] } else { [0, 1, 2, 3] };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let uses = order.map(|i| {
            let arc = nets[s][i];
            let control_points = (0..3)
                .map(|k| {
                    let j = if lower { 2 - k } else { k };
                    let p = arc[j] - frame.origin;
                    let uv = [p.dot(frame.x_axis), p.dot(frame.y_axis)];
                    for q in 0..2 {
                        lo[q] = lo[q].min(uv[q]);
                        hi[q] = hi[q].max(uv[q]);
                    }
                    WeightedUv {
                        position: uv,
                        weight: WEIGHTS[j],
                    }
                })
                .collect();
            (
                s * 4 + i,
                orient,
                PCurve2D::NurbsCurve {
                    degree: 2,
                    knots: K.to_vec(),
                    control_points,
                    domain: UNIT,
                },
            )
        });
        b.face(
            Surface3D::Plane { frame },
            SurfaceDomain {
                u: ParameterRange {
                    min: lo[0],
                    max: hi[0],
                },
                v: ParameterRange {
                    min: lo[1],
                    max: hi[1],
                },
            },
            sense,
            uses,
        );
    }
    b.finish()
}

// Keep the stock and untouched cap handles; a subdivided periodic wall
// and circular rim carry explicit split ancestry rather than being renamed
// to unrelated geometry. All genuinely new IDs reserve their own prefix.
fn publish(
    source: &BrepBodyV2,
    tool: &BrepBodyV2,
    wall: &Face,
    saved: &Face,
    tool_face: &Face,
    mut b: BrepBodyV2,
    keep_lower: bool,
    intersection: bool,
    tol: f64,
) -> R<BooleanResultV2> {
    let prefix = unused_prefix(source, "oblique-cylinder", &tool_face.id.0);
    let ref_in = |s: &BrepBodyV2, entity| TopologyRef {
        body: s.id.clone(),
        entity,
    };
    let ref_out = |entity| ref_in(source, entity);
    let kept = usize::from(!keep_lower);
    let saved_lid = saved
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("source cap loop missing"))?;
    let wall_lid = wall
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("source wall loop missing"))?;
    let saved_loop = source
        .loops
        .iter()
        .find(|l| &l.id == saved_lid)
        .ok_or_else(|| unsupported("source cap loop absent"))?;
    let wall_loop = source
        .loops
        .iter()
        .find(|l| &l.id == wall_lid)
        .ok_or_else(|| unsupported("source wall loop absent"))?;
    let [old_cap_use] = saved_loop.coedges.as_slice() else {
        return Err(unsupported("source cap needs one full circle use"));
    };
    let old_cap = source
        .coedges
        .iter()
        .find(|c| &c.id == old_cap_use)
        .ok_or_else(|| unsupported("source cap use absent"))?;
    let saved_rim = source
        .edges
        .iter()
        .find(|e| e.id == old_cap.edge)
        .ok_or_else(|| unsupported("source circle master absent"))?;
    let old_seam = source
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Line { .. }))
        .ok_or_else(|| unsupported("source seam master absent"))?;

    let vertices: Vec<_> = b
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if i == kept * 4 {
                saved_rim.start.clone()
            } else {
                VertexId(format!("{prefix}{}", v.id.0))
            }
        })
        .collect();
    let edges: Vec<_> = b
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            if i == 8 {
                old_seam.id.clone()
            } else {
                EdgeId(format!("{prefix}{}", e.id.0))
            }
        })
        .collect();
    let coedges: Vec<_> = b
        .coedges
        .iter()
        .map(|c| CoedgeId(format!("{prefix}{}", c.id.0)))
        .collect();
    let loops: Vec<_> = b
        .loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i == 4 + kept {
                saved_lid.clone()
            } else {
                LoopId(format!("{prefix}{}", l.id.0))
            }
        })
        .collect();
    let faces: Vec<_> = b
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            if i == 4 + kept {
                saved.id.clone()
            } else {
                FaceId(format!("{prefix}{}", f.id.0))
            }
        })
        .collect();

    // Builder IDs are owned format-generated record keys, so remap every
    // reference together by the actual insertion tables before changing IDs.
    use std::collections::BTreeMap;
    let vm = b
        .vertices
        .iter()
        .map(|v| v.id.clone())
        .zip(vertices.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    let em = b
        .edges
        .iter()
        .map(|e| e.id.clone())
        .zip(edges.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    let cm = b
        .coedges
        .iter()
        .map(|c| c.id.clone())
        .zip(coedges.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    let lm = b
        .loops
        .iter()
        .map(|l| l.id.clone())
        .zip(loops.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    let fm = b
        .faces
        .iter()
        .map(|f| f.id.clone())
        .zip(faces.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    for v in &mut b.vertices {
        v.id = vm[&v.id].clone();
    }
    for e in &mut b.edges {
        e.id = em[&e.id].clone();
        e.start = vm[&e.start].clone();
        e.end = vm[&e.end].clone();
    }
    for c in &mut b.coedges {
        c.id = cm[&c.id].clone();
        c.edge = em[&c.edge].clone();
        c.twin = c.twin.as_ref().map(|id| cm[id].clone());
    }
    for l in &mut b.loops {
        l.id = lm[&l.id].clone();
        for id in &mut l.coedges {
            *id = cm[id].clone();
        }
    }
    for f in &mut b.faces {
        f.id = fm[&f.id].clone();
        f.outer_loop = f.outer_loop.as_ref().map(|id| lm[id].clone());
    }
    b.shells[0].id = source.shells[0].id.clone();
    for id in &mut b.shells[0].faces {
        *id = fm[id].clone();
    }

    let retain = |id: TopologyId| PreservedTopology {
        from: ref_out(id.clone()),
        to: ref_out(id),
    };
    let mut preserved = vec![
        retain(TopologyId::Shell(source.shells[0].id.clone())),
        retain(TopologyId::Face(saved.id.clone())),
        retain(TopologyId::Loop(saved_lid.clone())),
        retain(TopologyId::Vertex(saved_rim.start.clone())),
        retain(TopologyId::Edge(old_seam.id.clone())),
        PreservedTopology {
            from: ref_in(tool, TopologyId::Face(tool_face.id.clone())),
            to: ref_out(TopologyId::Face(faces[5 - kept].clone())),
        },
    ];
    let split_handle = |from, into: Vec<TopologyId>| SplitTopology {
        from: ref_out(from),
        into: into.into_iter().map(ref_out).collect(),
    };
    let mut split = vec![
        split_handle(
            TopologyId::Face(wall.id.clone()),
            faces[..4].iter().cloned().map(TopologyId::Face).collect(),
        ),
        split_handle(
            TopologyId::Loop(wall_lid.clone()),
            loops[..4].iter().cloned().map(TopologyId::Loop).collect(),
        ),
        split_handle(
            TopologyId::Edge(saved_rim.id.clone()),
            edges[kept * 4..kept * 4 + 4]
                .iter()
                .cloned()
                .map(TopologyId::Edge)
                .collect(),
        ),
        split_handle(
            TopologyId::Coedge(old_cap.id.clone()),
            coedges[16 + kept * 4..20 + kept * 4]
                .iter()
                .cloned()
                .map(TopologyId::Coedge)
                .collect(),
        ),
    ];
    for cid in &wall_loop.coedges {
        let Some(c) = source.coedges.iter().find(|c| &c.id == cid) else {
            continue;
        };
        if c.edge == old_seam.id {
            let j = if c.orientation == Forward { 13 } else { 3 };
            preserved.push(PreservedTopology {
                from: ref_out(TopologyId::Coedge(c.id.clone())),
                to: ref_out(TopologyId::Coedge(coedges[j].clone())),
            });
        } else if c.edge == saved_rim.id {
            split.push(split_handle(
                TopologyId::Coedge(c.id.clone()),
                (0..4)
                    .map(|i| TopologyId::Coedge(coedges[i * 4 + kept * 2].clone()))
                    .collect(),
            ));
        }
    }
    let merged = if intersection {
        vec![MergedTopology {
            from: vec![
                ref_out(TopologyId::Body(source.id.clone())),
                ref_in(tool, TopologyId::Body(tool.id.clone())),
            ],
            into: ref_out(TopologyId::Body(source.id.clone())),
        }]
    } else {
        preserved.push(retain(TopologyId::Body(source.id.clone())));
        Vec::new()
    };
    // Certify the actual renamed/persisted shell, not merely the builder's
    // transient records. Other spline families can use their own validators.
    proof(&b, tol)?;
    finish_with_splits(source, tool, vec![b], preserved, split, merged, tol)
}

pub(super) fn try_cut(
    source: &BrepBodyV2,
    wall: &Face,
    tool: &BrepBodyV2,
    intersection: bool,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        return None;
    };
    // The bounded family works in the stock's saved, common local frame.
    // Keep its placement unchanged, even at rotated survey coordinates.
    if frame != Plane::xy() || source.placement != tool.placement {
        return None;
    }
    let stock = CertifiedSolid::from_body(source, tol).ok()?;
    let (cut, outward_up) = stock
        .oblique_cylinder_cutter(&wall.id, tool)
        .ok()
        .flatten()?;
    Some((|| {
        let Surface3D::Plane { frame } = cut.surface else {
            return Err(unsupported("missing certified tool plane"));
        };
        let g =
            Graph::from_plane(frame).ok_or_else(|| unsupported("unrepresentable plane ratios"))?;
        let keep_lower = intersection == outward_up;
        let retained_z = if keep_lower {
            wall.domain.v.min
        } else {
            wall.domain.v.max
        };
        let saved = source
            .faces
            .iter()
            .find(
                |f| matches!(f.surface, Surface3D::Plane { frame } if frame.origin.z == retained_z),
            )
            .ok_or_else(|| unsupported("missing retained stock disk"))?;
        let Surface3D::Plane { frame: cap_frame } = saved.surface else {
            return Err(unsupported("retained cap lost plane ownership"));
        };
        let constant = Graph {
            z: retained_z,
            dx: 0.,
            dy: 0.,
        };
        let (below, above, frames) = if keep_lower {
            (constant, g, [cap_frame, frame])
        } else {
            (g, constant, [frame, cap_frame])
        };
        let b = template(
            source.id.clone(),
            source.placement,
            radius,
            below,
            above,
            frames,
        )?;
        publish(
            source,
            tool,
            wall,
            saved,
            cut,
            b,
            keep_lower,
            intersection,
            tol,
        )
    })())
}
