//! A single material cut for an owned, collinear setback run. Partition the
//! resulting planar bevel at its authored stations, keeping each requested
//! face and the actual pair of longitudinal descendants of each source rail.
use super::super::edge_chain::certify_unordered_straight_run;
use super::*;

const OP: &str = "chamfer_edges";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn incomplete(reason: &'static str) -> BrepV2Error {
    unsupported(OP, reason)
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

pub(super) struct Run {
    axis: usize,
    stations: Vec<(VertexId, f64)>,
    supports: [LoopId; 2],
    patches: Vec<(EdgeId, FaceId)>,
}

pub(super) fn detect(
    body: &BrepBodyV2,
    selected: &BTreeSet<EdgeId>,
    members: &[(EdgeId, f64, FaceId)],
    t: f64,
) -> Option<Run> {
    let [first, rest @ ..] = members else {
        return None;
    };
    if rest.is_empty() || rest.iter().any(|m| m.1 != first.1) {
        return None;
    }
    let source = certify_unordered_straight_run(body, selected, t).ok()?;
    let Curve3D::Line { start, end } = source.rail.curve else {
        return None;
    };
    // This branch constructs exact coordinate-plane stations. Non-cardinal
    // supports retain their existing bevel path; no geometric snapping.
    let axis = xyz(cardinal_rail_direction(start, end)?)
        .iter()
        .position(|q| *q != 0.)?;
    let lo = xyz(start)[axis].min(xyz(end)[axis]);
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let faces: BTreeMap<_, _> = members.iter().map(|(e, _, f)| (e, f)).collect();
    let mut order = source.order;
    let e = edges[&order[0]];
    let Curve3D::Line { start, end } = e.curve else {
        return None;
    };
    if xyz(start)[axis].min(xyz(end)[axis]) != lo {
        order.reverse();
    }
    let mut stations: Vec<_> = body
        .vertices
        .iter()
        .filter(|v| source.stations.contains(&v.id))
        .map(|v| (v.id.clone(), xyz(v.position)[axis]))
        .collect();
    stations.sort_by(|a, b| a.1.total_cmp(&b.1));
    let patches = order
        .into_iter()
        .map(|e| (e.clone(), faces[&e].clone()))
        .collect();
    Some(Run {
        axis,
        stations,
        supports: source.owner_loops,
        patches,
    })
}

impl Run {
    pub(super) fn first_face(&self) -> &FaceId {
        &self.patches[0].1
    }
}

fn opposed(orientation: Orientation) -> Orientation {
    match orientation {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

fn endpoints<'a>(e: &'a Edge, c: &Coedge) -> [&'a VertexId; 2] {
    match c.orientation {
        Orientation::Forward => [&e.start, &e.end],
        Orientation::Reversed => [&e.end, &e.start],
    }
}

fn point_uv(frame: Plane, p: Vec3) -> [f64; 2] {
    let d = p - frame.origin;
    [d.dot(frame.x_axis), d.dot(frame.y_axis)]
}

fn line_uv(start: [f64; 2], end: [f64; 2], orientation: Orientation) -> PCurve2D {
    let (start, end) = if orientation == Orientation::Forward {
        (start, end)
    } else {
        (end, start)
    };
    PCurve2D::Line {
        start,
        end,
        domain: UNIT,
    }
}

fn surface_frame(f: &Face) -> ResultV2<Plane> {
    match f.surface {
        Surface3D::Plane { frame } => Ok(frame),
        _ => Err(incomplete("bevel boundary no longer owns a planar support")),
    }
}

fn master(id: EdgeId, a: &Vertex, z: &Vertex) -> Edge {
    Edge {
        id,
        start: a.id.clone(),
        end: z.id.clone(),
        curve: Curve3D::Line {
            start: a.position,
            end: z.position,
        },
        domain: UNIT,
    }
}

struct Side {
    old_edge: EdgeId,
    old_cap_use: CoedgeId,
    old_owner_use: CoedgeId,
    owner_loop: LoopId,
    verts: Vec<Vertex>,
    rails: Vec<Edge>,
    cap_rows: Vec<Coedge>,
    owner_rows: Vec<Coedge>,
}

struct Clipped<'a> {
    body: &'a BrepBodyV2,
    verts: BTreeMap<&'a VertexId, &'a Vertex>,
    edges: BTreeMap<&'a EdgeId, &'a Edge>,
    uses: BTreeMap<&'a CoedgeId, &'a Coedge>,
}

impl<'a> Clipped<'a> {
    fn side_owner(&self, cap: &Coedge, support: &LoopId) -> Option<&'a Coedge> {
        let twin = self.uses.get(cap.twin.as_ref()?)?;
        self.body
            .loops
            .iter()
            .any(|l| &l.id == support && l.coedges.contains(&twin.id))
            .then_some(*twin)
    }

    fn split_side(&self, run: &Run, cap: &Coedge, cap_frame: Plane, lane: usize) -> ResultV2<Side> {
        let (owner_loop, owner) = run
            .supports
            .iter()
            .find_map(|l| self.side_owner(cap, l).map(|owner| (l, owner)))
            .ok_or_else(|| incomplete("lost the cap border on its original owning support"))?;
        let owner_frame = surface_frame(
            self.body
                .faces
                .iter()
                .find(|f| f.outer_loop.as_ref() == Some(owner_loop))
                .ok_or_else(|| incomplete("lost the clipped owning face"))?,
        )?;
        let edge = self.edges[&cap.edge];
        let [a, z] = endpoints(edge, cap).map(|id| self.verts[id]);
        let (low, high, cap_sense) = if lane == 0 {
            (a, z, Orientation::Forward)
        } else {
            (z, a, Orientation::Reversed)
        };
        let a = xyz(low.position);
        let z = xyz(high.position);
        let k = run.axis;
        if !(a[k] < z[k]) || (0..3).any(|i| i != k && a[i] != z[i]) {
            return Err(incomplete(
                "clipped bevel border is not parallel to the owned rail",
            ));
        }
        let mut verts = Vec::with_capacity(run.patches.len() + 1);
        verts.push(low.clone());
        for (station, p) in &run.stations {
            if !(a[k] < *p && *p < z[k]) {
                return Err(incomplete(
                    "clipped bevel does not span the requested stations",
                ));
            }
            // Both other coordinates come from the actual longitudinal
            // master. Substituting the authored station is its exact
            // intersection with that transverse coordinate plane.
            let mut xyz = a;
            xyz[k] = *p;
            verts.push(Vertex {
                id: VertexId(format!(
                    "{}/bevel-station/{lane}/{}",
                    run.first_face().0,
                    station.0
                )),
                position: Vec3::new(xyz[0], xyz[1], xyz[2]),
            });
        }
        verts.push(high.clone());

        let PCurve2D::Line { start, end, .. } = owner.pcurve else {
            return Err(incomplete("clipped owner lost its affine trim"));
        };
        let (low_uv, high_uv) = if cap_sense == Orientation::Forward {
            (end, start)
        } else {
            (start, end)
        };
        let cap_uv: Vec<_> = verts
            .iter()
            .map(|v| point_uv(cap_frame, v.position))
            .collect();
        let mut owner_uv: Vec<_> = verts
            .iter()
            .map(|v| point_uv(owner_frame, v.position))
            .collect();
        // Do not re-author the ends at surviving neighbors of the old loop.
        owner_uv[0] = low_uv;
        owner_uv[verts.len() - 1] = high_uv;
        let mut rails = Vec::new();
        let mut cap_rows = Vec::new();
        let mut owner_rows = Vec::new();
        for (i, (_, f)) in run.patches.iter().enumerate() {
            let e = master(
                EdgeId(format!("{}/setback/{lane}", f.0)),
                &verts[i],
                &verts[i + 1],
            );
            let cap_id = CoedgeId(format!("{}/bevel-use/{lane}", f.0));
            let owner_id = CoedgeId(format!("{}/owner-use/{lane}", f.0));
            cap_rows.push(Coedge {
                id: cap_id.clone(),
                edge: e.id.clone(),
                orientation: cap_sense,
                twin: Some(owner_id.clone()),
                pcurve: line_uv(cap_uv[i], cap_uv[i + 1], cap_sense),
            });
            owner_rows.push(Coedge {
                id: owner_id,
                edge: e.id.clone(),
                orientation: opposed(cap_sense),
                twin: Some(cap_id),
                pcurve: line_uv(owner_uv[i], owner_uv[i + 1], opposed(cap_sense)),
            });
            rails.push(e);
        }
        Ok(Side {
            old_edge: edge.id.clone(),
            old_cap_use: cap.id.clone(),
            old_owner_use: owner.id.clone(),
            owner_loop: owner_loop.clone(),
            verts,
            rails,
            cap_rows,
            owner_rows,
        })
    }
}

fn chart_domain(uses: [&Coedge; 4]) -> ResultV2<SurfaceDomain> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for c in uses {
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(incomplete("bevel patch must have affine boundary trims"));
        };
        for k in 0..2 {
            lo[k] = lo[k].min(start[k]).min(end[k]);
            hi[k] = hi[k].max(start[k]).max(end[k]);
        }
    }
    Ok(SurfaceDomain {
        u: ParameterRange {
            min: lo[0],
            max: hi[0],
        },
        v: ParameterRange {
            min: lo[1],
            max: hi[1],
        },
    })
}

/// The caller already made one material clip. Each new seam below owns two
/// opposite uses on adjacent patches; it is not another material cut.
pub(super) fn partition(b: &mut BrepBodyV2, run: &Run) -> ResultV2<Vec<SplitTopology>> {
    let g = Clipped {
        body: b,
        verts: b.vertices.iter().map(|v| (&v.id, v)).collect(),
        edges: b.edges.iter().map(|e| (&e.id, e)).collect(),
        uses: b.coedges.iter().map(|c| (&c.id, c)).collect(),
    };
    let cap = b
        .faces
        .iter()
        .find(|f| &f.id == run.first_face())
        .ok_or_else(|| incomplete("missing material bevel before station split"))?
        .clone();
    let frame = surface_frame(&cap)?;
    let cap_ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == cap.outer_loop.as_ref())
        .ok_or_else(|| incomplete("missing material bevel ring"))?;
    let [a, c, d, e] = cap_ring.coedges.as_slice() else {
        return Err(incomplete(
            "stationed bevel needs two longitudinal borders and two end borders",
        ));
    };
    let ring = [a, c, d, e].map(|id| g.uses[id]);
    let k = run.axis;
    let start = (0..4)
        .find(|&i| {
            let c = ring[i];
            let [a, z] = endpoints(g.edges[&c.edge], c).map(|v| xyz(g.verts[v].position)[k]);
            a < z && run.supports.iter().any(|l| g.side_owner(c, l).is_some())
        })
        .ok_or_else(|| incomplete("missing directed longitudinal bevel border"))?;
    let [a, upper, z, lower] = [0, 1, 2, 3].map(|i| ring[(start + i) % 4]);
    let [a, z] = [
        g.split_side(run, a, frame, 0)?,
        g.split_side(run, z, frame, 1)?,
    ];
    let (upper, lower) = (upper.clone(), lower.clone());
    let cap_lid = cap_ring.id.clone();
    let n = run.patches.len();

    let mut seams = Vec::with_capacity(n - 1);
    let mut low_use = vec![lower];
    let mut high_use = Vec::with_capacity(n);
    for i in 1..n {
        let (p, z) = (&a.verts[i], &z.verts[i]);
        let (station, _) = &run.stations[i - 1];
        let seam = master(
            EdgeId(format!("{}/bevel-seam/{}", run.first_face().0, station.0)),
            p,
            z,
        );
        let high = CoedgeId(format!("{}/upper-use", run.patches[i - 1].1 .0));
        let low = CoedgeId(format!("{}/lower-use", run.patches[i].1 .0));
        let uv = [point_uv(frame, p.position), point_uv(frame, z.position)];
        high_use.push(Coedge {
            id: high.clone(),
            edge: seam.id.clone(),
            orientation: Orientation::Forward,
            twin: Some(low.clone()),
            pcurve: line_uv(uv[0], uv[1], Orientation::Forward),
        });
        low_use.push(Coedge {
            id: low,
            edge: seam.id.clone(),
            orientation: Orientation::Reversed,
            twin: Some(high),
            pcurve: line_uv(uv[0], uv[1], Orientation::Reversed),
        });
        seams.push(seam);
    }
    high_use.push(upper);

    let entity = |edge: EdgeId| TopologyRef {
        body: b.id.clone(),
        entity: TopologyId::Edge(edge),
    };
    let splits = run
        .patches
        .iter()
        .enumerate()
        .map(|(i, (old, _))| SplitTopology {
            from: entity(old.clone()),
            into: vec![entity(a.rails[i].id.clone()), entity(z.rails[i].id.clone())],
        })
        .collect();

    let mut new_faces = Vec::new();
    let mut new_loops = Vec::new();
    for (i, (_, face_id)) in run.patches.iter().enumerate() {
        let ring = [&a.cap_rows[i], &high_use[i], &z.cap_rows[i], &low_use[i]];
        let lid = LoopId(format!("{}/cap-loop", face_id.0));
        new_loops.push(Loop {
            id: lid.clone(),
            coedges: ring.map(|c| c.id.clone()).to_vec(),
        });
        let mut face = cap.clone();
        face.id = face_id.clone();
        face.outer_loop = Some(lid);
        face.domain = chart_domain(ring)?;
        new_faces.push(face);
    }
    // Old end boundaries stay exactly where the clip produced them, with
    // the same IDs and twins on the opposite physical sidewall.
    let retired_uses = [
        &a.old_cap_use,
        &a.old_owner_use,
        &z.old_cap_use,
        &z.old_owner_use,
    ];
    let retired_edges = [&a.old_edge, &z.old_edge];
    b.coedges.retain(|c| !retired_uses.contains(&&c.id));
    b.edges.retain(|e| !retired_edges.contains(&&e.id));
    b.faces.retain(|f| &f.id != run.first_face());
    b.loops.retain(|l| l.id != cap_lid);
    for side in [a, z] {
        let l = b
            .loops
            .iter_mut()
            .find(|l| l.id == side.owner_loop)
            .ok_or_else(|| incomplete("lost the longitudinal owning loop"))?;
        let at = l
            .coedges
            .iter()
            .position(|id| id == &side.old_owner_use)
            .ok_or_else(|| incomplete("lost the longitudinal owning trim"))?;
        let mut ids: Vec<_> = side.owner_rows.iter().map(|c| c.id.clone()).collect();
        if side.owner_rows[0].orientation == Orientation::Reversed {
            ids.reverse();
        }
        l.coedges.splice(at..=at, ids);
        b.vertices
            .extend(side.verts.into_iter().skip(1).take(n - 1));
        b.edges.extend(side.rails);
        b.coedges.extend(side.owner_rows);
        b.coedges.extend(side.cap_rows);
    }
    b.edges.extend(seams);
    b.coedges.extend(high_use.into_iter().take(n - 1));
    b.coedges.extend(low_use.into_iter().skip(1));
    let shell = b
        .shells
        .iter_mut()
        .find(|s| s.faces.contains(run.first_face()))
        .ok_or_else(|| incomplete("lost the material bevel shell"))?;
    let at = shell
        .faces
        .iter()
        .position(|id| id == run.first_face())
        .unwrap();
    shell
        .faces
        .splice(at..=at, new_faces.iter().map(|f| f.id.clone()));
    b.faces.extend(new_faces);
    b.loops.extend(new_loops);
    Ok(splits)
}

pub(super) fn attach_lineage(evolution: &mut TopologyEvolution, splits: Vec<SplitTopology>) {
    let from: BTreeSet<_> = splits.iter().map(|s| s.from.entity.clone()).collect();
    let into: BTreeSet<_> = splits
        .iter()
        .flat_map(|s| s.into.iter().map(|v| v.entity.clone()))
        .collect();
    evolution.deleted.retain(|r| !from.contains(&r.entity));
    evolution.created.retain(|r| !into.contains(&r.entity));
    evolution.split.extend(splits);
}
