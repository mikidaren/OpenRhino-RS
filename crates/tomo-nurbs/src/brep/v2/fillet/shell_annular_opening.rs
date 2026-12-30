//! Open a cap of a perforated prism after finite containment is proved.
//! O−O′ and H′−H are separate coplanar regions. All four rims keep the
//! directed owners of their original exterior or displaced cavity wall.
use super::*;

pub(super) fn sew(
    body: &BrepBodyV2,
    cavity: BrepBodyV2,
    selected: &BTreeSet<FaceId>,
    tolerance: f64,
) -> R<EditedBody> {
    validate::nested_prism_clearance(body, &cavity, selected, tolerance)?;
    let opening = selected.first().ok_or_else(ambiguous)?;
    let cap_index = body
        .faces
        .iter()
        .position(|f| &f.id == opening)
        .ok_or_else(ambiguous)?;
    let cap = &body.faces[cap_index];
    let inside = Index::new(&cavity);
    let displaced = inside.faces.get(opening).ok_or_else(ambiguous)?;
    if cap.surface != displaced.surface
        || cap.orientation != displaced.orientation
        || cap.inner_loops.iter().collect::<BTreeSet<_>>()
            != displaced.inner_loops.iter().collect::<BTreeSet<_>>()
    {
        return Err(ambiguous());
    }

    let prefix = fresh_prefix(body, "shell:annular:");
    let loop_id = |id: &LoopId| LoopId(label(&prefix, "inner-l", &id.0));
    let coedge_id = |id: &CoedgeId| CoedgeId(label(&prefix, "inner-c", &id.0));
    let mut flange = cap.clone();
    flange.inner_loops = vec![loop_id(&inside.face_loop(displaced)?.id)];
    if !cap.inner_loops.is_empty() {
        flange.id = FaceId(label(&prefix, "flange-f", &cap.id.0));
    }
    let mut rims = vec![flange];
    for hole in &cap.inner_loops {
        let ring = inside.loops.get(hole).ok_or_else(ambiguous)?;
        let mut liner = cap.clone();
        liner.id = FaceId(label(&prefix, "liner-f", &hole.0));
        liner.outer_loop = Some(loop_id(hole));
        liner.inner_loops = vec![hole.clone()];
        liner.domain = tight_domain(ring.coedges.iter().map(|id| inside.uses[id]))?;
        rims.push(liner);
    }
    let mut splits = Children::new();
    if rims.len() > 1 {
        splits.insert(
            TopologyId::Face(cap.id.clone()),
            rims.iter()
                .map(|f| TopologyId::Face(f.id.clone()))
                .collect(),
        );
    }

    let mut out = body.clone();
    out.faces.splice(cap_index..=cap_index, rims);
    out.faces.extend(
        cavity
            .faces
            .into_iter()
            .filter(|f| &f.id != opening)
            .map(|mut f| {
                f.id = FaceId(label(&prefix, "inner-f", &f.id.0));
                f.orientation = invert(f.orientation);
                f.outer_loop = f.outer_loop.as_ref().map(loop_id);
                f.inner_loops = f.inner_loops.iter().map(loop_id).collect();
                f
            }),
    );
    out.shells[0].faces = out.faces.iter().map(|f| f.id.clone()).collect();
    out.loops.extend(cavity.loops.into_iter().map(|l| Loop {
        id: loop_id(&l.id),
        coedges: l.coedges.iter().rev().map(coedge_id).collect(),
    }));
    for c in cavity.coedges {
        let mut inside = reverse_inner(&c, &prefix)?;
        inside.twin = c.twin.as_ref().map(coedge_id);
        out.coedges.push(inside);
    }
    out.edges.extend(cavity.edges.into_iter().map(|mut e| {
        e.id = inner_edge(&prefix, &e.id);
        e.start = inner_vertex(&prefix, &e.start);
        e.end = inner_vertex(&prefix, &e.end);
        e
    }));
    out.vertices
        .extend(cavity.vertices.into_iter().map(|mut v| {
            v.id = inner_vertex(&prefix, &v.id);
            v
        }));
    validate::validate(&out, tolerance)?;
    let evolution = topology_evolution(body, &out, splits)?;
    Ok(EditedBody {
        body: out,
        evolution,
    })
}
