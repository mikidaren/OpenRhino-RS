//! Fail-closed convex-input planar Booleans and transverse axial cylinder cuts.
//! No tessellation, endpoint welding or tolerance-based geometry replacement.
use super::super::{
    edit, validate, BodyId, BrepBodyV2, BrepV2Error, Curve3D, Face, FaceId, MergedTopology,
    Orientation, PCurve2D, ParameterRange, PreservedTopology, ShellKind, SplitTopology, Surface3D,
    TopologyEvolution, TopologyId, TopologyRef,
};
use super::arrangement::{
    ArrangementLimits, ArrangementPatch, FragmentLocation, HalfSpaceEvidence, HalfSpaceSide,
};
use super::classify::{CertifiedSolid, PointLocation};
use super::cylinder_stitch::stitch_axis_cylinder_cut;
use super::cylinder_trim::split_cylinder_wall;
use super::ssi_analytic::{
    intersect_supports, SsiConicKind, SsiCurve, SsiParameterMap, SupportIntersection,
};
use super::stitch::StitchedShell;
use super::stitch_adapter::{stitch_convex_fragments, FragmentSense, SelectedConvexFragment};
use super::trim_split::ConvexPlanarFragment;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Plane;

type R<T> = Result<T, BrepV2Error>;
type Key = (BodyId, TopologyId);
const OP: &str = "boolean_v2";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const MAX_FACES: usize = 64;
const MAX_VERTICES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOpV2 {
    Union,
    Intersection,
    Difference,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BooleanResultV2 {
    pub bodies: Vec<BrepBodyV2>,
    pub evolution: TopologyEvolution,
}

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}

fn input_error(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn certify(body: &BrepBodyV2, tolerance: f64) -> R<CertifiedSolid> {
    if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || body.faces.len() > MAX_FACES
        || body.vertices.len() > MAX_VERTICES
        || body.faces.iter().any(|f| {
            !matches!(f.surface, Surface3D::Plane { .. })
                || f.outer_loop.is_none()
                || !f.inner_loops.is_empty()
        })
        || body
            .edges
            .iter()
            .any(|e| e.domain != UNIT || !matches!(e.curve, Curve3D::Line { .. }))
        || body
            .coedges
            .iter()
            .any(|c| !matches!(c.pcurve, PCurve2D::Line { domain, .. } if domain == UNIT))
    {
        return Err(unsupported(
            "expected one bounded convex planar shell with unit linear trims",
        ));
    }
    let proof = CertifiedSolid::from_body(body, tolerance)?;
    let positions: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
    for e in &body.edges {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported("encountered a non-linear master edge"));
        };
        if positions.get(&e.start) != Some(&start) || positions.get(&e.end) != Some(&end) {
            return Err(unsupported(
                "a master LINE does not have its exact authored endpoints",
            ));
        }
    }
    Ok(proof)
}

/// Every opposing supporting halfspace is affine. Testing ALL vertices of
/// the certified convex source is a proof about its complete volume. A
/// single transverse support gives a real Boolean cut, not a guess from a
/// sampled point. Boundary-band or multi-cut cases are not treated as exact.
enum Relation {
    StrictlyInside,
    SingleCut(FaceId),
    Unresolved,
}

fn relation(source: &BrepBodyV2, tool: &BrepBodyV2, proof: &CertifiedSolid) -> Relation {
    let mut crossed = None;
    for face in &tool.faces {
        let (mut inside, mut outside) = (false, false);
        for v in &source.vertices {
            match proof.classify_face_local(&face.id, v.position) {
                Ok(PointLocation::Inside) => inside = true,
                Ok(PointLocation::Outside) => outside = true,
                Ok(PointLocation::Boundary) | Err(_) => return Relation::Unresolved,
            }
        }
        if outside {
            if !inside || crossed.replace(face.id.clone()).is_some() {
                return Relation::Unresolved;
            }
        }
    }
    crossed.map_or(Relation::StrictlyInside, Relation::SingleCut)
}

fn keys(body: &BrepBodyV2) -> BTreeSet<Key> {
    let mut set = BTreeSet::from([(body.id.clone(), TopologyId::Body(body.id.clone()))]);
    macro_rules! add {
        ($rows:ident, $kind:ident) => {
            set.extend(
                body.$rows
                    .iter()
                    .map(|r| (body.id.clone(), TopologyId::$kind(r.id.clone()))),
            );
        };
    }
    add!(shells, Shell);
    add!(faces, Face);
    add!(loops, Loop);
    add!(coedges, Coedge);
    add!(edges, Edge);
    add!(vertices, Vertex);
    set
}

fn key(r: &TopologyRef) -> Key {
    (r.body.clone(), r.entity.clone())
}

fn to_ref(k: &Key) -> TopologyRef {
    TopologyRef {
        body: k.0.clone(),
        entity: k.1.clone(),
    }
}

fn raw_id(id: &TopologyId) -> &str {
    match id {
        TopologyId::Body(id) => &id.0,
        TopologyId::Shell(id) => &id.0,
        TopologyId::Face(id) => &id.0,
        TopologyId::Loop(id) => &id.0,
        TopologyId::Coedge(id) => &id.0,
        TopologyId::Edge(id) => &id.0,
        TopologyId::Vertex(id) => &id.0,
    }
}

pub(super) fn unused_prefix(body: &BrepBodyV2, kind: &str, name: &str) -> String {
    let all = keys(body);
    let mut prefix = format!("boolean:{kind}:{}:{name}:", name.len());
    while all.iter().any(|(_, id)| raw_id(id).starts_with(&prefix)) {
        prefix.push(':');
    }
    prefix
}

/// Complete and audit all source/result names, including unchanged handles.
/// A lineage entry cannot claim a stale ref, reuse a target, or both preserve
/// and delete the same source. Native output validation is always final.
fn finish(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    bodies: Vec<BrepBodyV2>,
    preserved: Vec<PreservedTopology>,
    merged: Vec<MergedTopology>,
    tolerance: f64,
) -> R<BooleanResultV2> {
    finish_with_splits(
        left,
        right,
        bodies,
        preserved,
        Vec::new(),
        merged,
        tolerance,
    )
}

pub(super) fn finish_with_splits(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    bodies: Vec<BrepBodyV2>,
    preserved: Vec<PreservedTopology>,
    split: Vec<SplitTopology>,
    merged: Vec<MergedTopology>,
    tolerance: f64,
) -> R<BooleanResultV2> {
    let original: BTreeSet<_> = keys(left).into_iter().chain(keys(right)).collect();
    let mut output = BTreeSet::new();
    let mut body_ids = BTreeSet::new();
    for b in &bodies {
        if !body_ids.insert(b.id.clone()) {
            return Err(unsupported("two output records share one BodyId"));
        }
        validate::validate(b, tolerance)?;
        output.extend(keys(b));
    }
    let mut from = BTreeSet::new();
    let mut to = BTreeSet::new();
    let mut track_from = |r: &TopologyRef| {
        let k = key(r);
        original.contains(&k) && from.insert(k)
    };
    let mut track_to = |r: &TopologyRef| {
        let k = key(r);
        output.contains(&k) && to.insert(k)
    };
    for p in &preserved {
        if !track_from(&p.from) || !track_to(&p.to) {
            return Err(unsupported("invalid preserved topology ownership"));
        }
    }
    for s in &split {
        if s.into.len() < 2 || !track_from(&s.from) || !s.into.iter().all(&mut track_to) {
            return Err(unsupported("invalid split topology ownership"));
        }
    }
    for m in &merged {
        if m.from.len() < 2 || !m.from.iter().all(&mut track_from) || !track_to(&m.into) {
            return Err(unsupported("invalid merged topology ownership"));
        }
    }
    Ok(BooleanResultV2 {
        bodies,
        evolution: TopologyEvolution {
            preserved,
            split,
            merged,
            created: output.difference(&to).map(to_ref).collect(),
            deleted: original.difference(&from).map(to_ref).collect(),
        },
    })
}

pub(super) fn preserve_all(body: &BrepBodyV2) -> Vec<PreservedTopology> {
    keys(body).into_iter().map(|k| {
        let r = to_ref(&k);
        PreservedTopology { from: r.clone(), to: r }
    }).collect()
}

pub(super) fn identity(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    keep: &[&BrepBodyV2],
    t: f64,
) -> R<BooleanResultV2> {
    let preserved = keep.iter().flat_map(|body| preserve_all(body)).collect();
    finish(
        left,
        right,
        keep.iter().map(|b| (*b).clone()).collect(),
        preserved,
        vec![],
        t,
    )
}

fn retain_body(body: &BrepBodyV2) -> PreservedTopology {
    let handle = TopologyRef {
        body: body.id.clone(),
        entity: TopologyId::Body(body.id.clone()),
    };
    PreservedTopology {
        from: handle.clone(),
        to: handle,
    }
}

fn parent_merge(a: &BrepBodyV2, b: &BrepBodyV2, into: &BrepBodyV2) -> MergedTopology {
    let br = |body: &BrepBodyV2| TopologyRef {
        body: body.id.clone(),
        entity: TopologyId::Body(body.id.clone()),
    };
    MergedTopology {
        from: vec![br(a), br(b)],
        into: br(into),
    }
}

fn rename(id: &mut String, prefix: &str) {
    id.insert_str(0, prefix);
}

fn renamed(id: &TopologyId, prefix: &str) -> R<TopologyId> {
    let mut id = id.clone();
    match &mut id {
        TopologyId::Body(_) => return Err(unsupported("cannot rename nested body handle")),
        TopologyId::Shell(id) => rename(&mut id.0, prefix),
        TopologyId::Face(id) => rename(&mut id.0, prefix),
        TopologyId::Loop(id) => rename(&mut id.0, prefix),
        TopologyId::Coedge(id) => rename(&mut id.0, prefix),
        TopologyId::Edge(id) => rename(&mut id.0, prefix),
        TopologyId::Vertex(id) => rename(&mut id.0, prefix),
    }
    Ok(id)
}

fn invert(o: Orientation) -> Orientation {
    match o {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

/// Strictly enclosed RHS: its actual authored faces form the inner shell;
/// invert their boundary orientation, not their geometry. The left master
/// supports and IDs are unchanged; RHS IDs are copied into a collision-free
/// namespace within the surviving left body.
/// Caller must separately prove common placement, convex closed components
/// and strict geometric containment. This only assembles the certified result.
pub(in crate::brep::v2) fn void_difference(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    tolerance: f64,
) -> R<BooleanResultV2> {
    let prefix = unused_prefix(left, "void", &right.id.0);
    let mut output = left.clone();
    let mut opposite = right.clone();
    for s in &mut opposite.shells {
        s.kind = ShellKind::Void;
        rename(&mut s.id.0, &prefix);
        for f in &mut s.faces {
            rename(&mut f.0, &prefix);
        }
    }
    for f in &mut opposite.faces {
        rename(&mut f.id.0, &prefix);
        f.orientation = invert(f.orientation);
        for id in f.outer_loop.iter_mut().chain(&mut f.inner_loops) {
            rename(&mut id.0, &prefix);
        }
    }
    for l in &mut opposite.loops {
        rename(&mut l.id.0, &prefix);
        l.coedges.reverse();
        for c in &mut l.coedges {
            rename(&mut c.0, &prefix);
        }
    }
    for c in &mut opposite.coedges {
        rename(&mut c.id.0, &prefix);
        rename(&mut c.edge.0, &prefix);
        if let Some(twin) = &mut c.twin {
            rename(&mut twin.0, &prefix);
        }
        c.orientation = invert(c.orientation);
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(unsupported("void reversal requires a linear trim"));
        };
        std::mem::swap(start, end);
    }
    for e in &mut opposite.edges {
        rename(&mut e.id.0, &prefix);
        rename(&mut e.start.0, &prefix);
        rename(&mut e.end.0, &prefix);
    }
    for v in &mut opposite.vertices {
        rename(&mut v.id.0, &prefix);
    }
    output.shells.extend(opposite.shells);
    output.faces.extend(opposite.faces);
    output.loops.extend(opposite.loops);
    output.coedges.extend(opposite.coedges);
    output.edges.extend(opposite.edges);
    output.vertices.extend(opposite.vertices);

    let mut preserved = Vec::new();
    for r in keys(left)
        .into_iter()
        .filter(|(_, e)| !matches!(e, TopologyId::Body(_)))
    {
        let r = to_ref(&r);
        preserved.push(PreservedTopology {
            from: r.clone(),
            to: r,
        });
    }
    for r in keys(right)
        .into_iter()
        .filter(|(_, e)| !matches!(e, TopologyId::Body(_)))
    {
        let to = TopologyRef {
            body: output.id.clone(),
            entity: renamed(&r.1, &prefix)?,
        };
        preserved.push(PreservedTopology {
            from: to_ref(&r),
            to,
        });
    }
    // Difference carries the minuend identity, not the tool as solid material.
    preserved.push(retain_body(left));
    finish(left, right, vec![output], preserved, Vec::new(), tolerance)
}

fn outward_support(tool: &BrepBodyV2, id: &FaceId) -> R<Plane> {
    let face = tool
        .faces
        .iter()
        .find(|f| &f.id == id)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(id.clone())))?;
    let Surface3D::Plane { mut frame } = face.surface else {
        return Err(unsupported("crossing support is not planar"));
    };
    if face.orientation == Orientation::Reversed {
        frame.y_axis = -frame.y_axis;
        frame.normal = -frame.normal;
    }
    Ok(frame)
}

/// There is a unique tool support cutting the source; all other tool
/// supports strictly contain the complete source hull. The exact native
/// convex split intersects the actual source rails and builds both cap
/// rings. The selected cap must therefore lie in the owned finite tool face,
/// not merely its infinite support. No tool-edge lineage is implied.
fn single_cut(
    source: &BrepBodyV2,
    tool: &BrepBodyV2,
    tool_proof: &CertifiedSolid,
    tool_face: &FaceId,
    keep_inside: bool,
    t: f64,
) -> R<BooleanResultV2> {
    let cut = outward_support(tool, tool_face)?;
    // Classification uses the exact chart cross product, whereas native
    // split evaluates the stored cutter normal. First prove that they
    // denote the exact same outward plane, not only tolerance-close frames.
    if !tool_proof.matches_outward_planar_support(tool_face, cut)? {
        return Err(unsupported(
            "stored cutter normal does not exactly match its certified chart plane",
        ));
    }
    let mut discard = format!("boolean:discard:{}:", source.id.0);
    while discard == source.id.0 || discard == tool.id.0 {
        discard.push(':');
    }
    let (n, p) = if keep_inside {
        (source.id.clone(), BodyId(discard))
    } else {
        (BodyId(discard), source.id.clone())
    };
    let cap_id = FaceId(unused_prefix(
        source,
        "cut",
        &format!("{}:{}:{}", tool.id.0.len(), tool.id.0, tool_face.0),
    ));
    let split = edit::split_plane(source, cut, n, p, cap_id.clone(), t)?;
    let kept = if keep_inside {
        split.negative
    } else {
        split.positive
    };
    if kept.id != source.id || !kept.faces.iter().any(|f| f.id == cap_id) {
        return Err(unsupported(
            "native split lost its selected cap or source namespace",
        ));
    }
    // Wave 2 split proves exact 3D intersections, but its derived 2D
    // chart may only be liftable within native validation tolerance. A
    // Boolean result needs the same exact chart/edge proof as the operands.
    certify(&kept, t)
        .map_err(|_| unsupported("selected split does not retain exact authored chart lifts"))?;
    let mut preserved = split
        .evolution
        .preserved
        .into_iter()
        .filter(|r| !matches!(r.from.entity, TopologyId::Body(_)) && r.to.body == kept.id)
        .collect::<Vec<_>>();
    for r in split.evolution.split {
        if matches!(r.from.entity, TopologyId::Body(_)) {
            continue;
        }
        let mut destinations = r.into.into_iter().filter(|to| to.body == kept.id);
        if let Some(to) = destinations.next() {
            if destinations.next().is_some() {
                return Err(unsupported(
                    "a kept source element has more than one native descendant",
                ));
            }
            preserved.push(PreservedTopology { from: r.from, to });
        }
    }
    preserved.push(PreservedTopology {
        from: TopologyRef {
            body: tool.id.clone(),
            entity: TopologyId::Face(tool_face.clone()),
        },
        to: TopologyRef {
            body: kept.id.clone(),
            entity: TopologyId::Face(cap_id),
        },
    });
    let merged = if keep_inside {
        vec![parent_merge(source, tool, &kept)]
    } else {
        preserved.push(retain_body(source));
        Vec::new()
    };
    finish(source, tool, vec![kept], preserved, merged, t)
}

/// Partition every actual face by every opposing support, retain the
/// oriented material boundary, and sew only paired exact owned intervals.
const MAX_ARRANGED_PATCHES: usize = 512;
const MAX_ARRANGED_USES: usize = 8192;

fn charge_patch(p: &ArrangementPatch, budget: &mut (usize, usize)) -> R<()> {
    budget.0 += 1;
    budget.1 += p.fragment.uses().len();
    if budget.0 > MAX_ARRANGED_PATCHES || budget.1 > MAX_ARRANGED_USES {
        return Err(unsupported(
            "combined Boolean face arrangement exceeds the bounded resource profile",
        ));
    }
    Ok(())
}

fn arrange_side(
    source: &BrepBodyV2,
    peer: &BrepBodyV2,
    tolerance: f64,
    budget: &mut (usize, usize),
    metric: bool,
) -> R<Vec<ArrangementPatch>> {
    let mut ids: Vec<_> = source.faces.iter().map(|f| &f.id).collect();
    ids.sort();
    let mut supports: Vec<_> = peer.faces.iter().map(|f| f.id.clone()).collect();
    supports.sort();
    let expected: Vec<_> = supports.iter().map(|f| face_handle(peer, f)).collect();
    let mut all = Vec::new();
    let peer_solid = CertifiedSolid::from_body(peer, tolerance)?;
    for id in ids {
        let expected_owner = face_handle(source, id);
        let whole = if metric {
            ConvexPlanarFragment::from_body_metric(source, id, tolerance)?
        } else {
            ConvexPlanarFragment::from_body(source, id, tolerance)?
        };
        // One affine strict separating halfspace proves this entire convex
        // authored face outside. Its boundary is not subdivided by unrelated
        // infinite supports. In particular this admits distant oblique
        // charts without transferring unnecessary inexact cut parameters.
        // Neighboring genuinely subdivided authored rails are matched by
        // exact common signed intervals at stitch, never by proximity.
        let mut separator = None;
        for support in &supports {
            let mut all_outside = true;
            for u in whole.uses() {
                if peer_solid.classify_face_local(support, u.start.point)? != PointLocation::Outside
                {
                    all_outside = false;
                    break;
                }
            }
            if all_outside {
                separator = Some(face_handle(peer, support));
                break;
            }
        }
        if let Some(witness) = separator {
            let p = ArrangementPatch {
                fragment: whole,
                evidence: vec![HalfSpaceEvidence {
                    support: witness.clone(),
                    side: HalfSpaceSide::Outside,
                }],
                location: FragmentLocation::OutsideAtLeastOne { witness },
            };
            charge_patch(&p, budget)?;
            all.push(p);
            continue;
        }
        let row = super::arrangement::arrange_convex_planar_face_mode(
            source,
            id,
            peer,
            &supports,
            tolerance,
            ArrangementLimits {
                supports: MAX_FACES,
                ..ArrangementLimits::default()
            },
            metric,
        )?;
        if row.source != expected_owner || row.support_order != expected || row.patches.is_empty() {
            return Err(unsupported(
                "arrangement omitted source or opposing support ownership",
            ));
        }
        for p in row.patches {
            if p.fragment.owner() != &expected_owner
                || p.evidence.len() != expected.len()
                || p.evidence
                    .iter()
                    .zip(&expected)
                    .any(|(e, r)| &e.support != r)
            {
                return Err(unsupported(
                    "arrangement patch lacks full opposing half-space evidence",
                ));
            }
            let outside = p.evidence.iter().find(|e| e.side == HalfSpaceSide::Outside);
            match (&p.location, outside) {
                (FragmentLocation::InsideAll, None) => {}
                (FragmentLocation::OutsideAtLeastOne { witness }, Some(e))
                    if witness == &e.support => {}
                _ => {
                    return Err(unsupported(
                        "arrangement classification disagrees with its actual support signs",
                    ))
                }
            }
            charge_patch(&p, budget)?;
            all.push(p);
        }
    }
    Ok(all)
}

fn choose_face(
    operation: BooleanOpV2,
    left_side: bool,
    p: &ArrangementPatch,
) -> Option<FragmentSense> {
    use BooleanOpV2::{Difference, Intersection, Union};
    use FragmentSense::{ReversedForSelection as Flipped, SelectedAsAuthored as Authored};
    let inside = matches!(p.location, FragmentLocation::InsideAll);
    match (operation, left_side, inside) {
        (Intersection, _, true) | (Union, _, false) | (Difference, true, false) => Some(Authored),
        (Difference, false, true) => Some(Flipped),
        _ => None,
    }
}

fn shell_handle(body: &BrepBodyV2) -> R<TopologyRef> {
    let [shell] = body.shells.as_slice() else {
        return Err(unsupported(
            "assembled Boolean requires one owned closed outer shell",
        ));
    };
    if shell.kind != ShellKind::Outer {
        return Err(unsupported(
            "assembled Boolean output is not one outer shell",
        ));
    }
    Ok(TopologyRef {
        body: body.id.clone(),
        entity: TopologyId::Shell(shell.id.clone()),
    })
}

fn topology_kind(id: &TopologyId) -> std::mem::Discriminant<TopologyId> {
    std::mem::discriminant(id)
}

fn finish_arranged(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    stitched: StitchedShell,
    tolerance: f64,
) -> R<BooleanResultV2> {
    let output = stitched.body;
    let source_keys: BTreeSet<_> = keys(left).into_iter().chain(keys(right)).collect();
    let output_keys = keys(&output);
    let mut seen = BTreeSet::new();
    let mut same_kind = BTreeMap::<Key, BTreeSet<Key>>::new();
    let output_shell = shell_handle(&output)?;
    for l in stitched.lineage {
        let dest = key(&l.output);
        if !output_keys.contains(&dest) || !seen.insert(dest.clone()) {
            return Err(unsupported(
                "arranged stitch references a missing or duplicate output handle",
            ));
        }
        if matches!(dest.1, TopologyId::Body(_)) {
            return Err(unsupported(
                "arranged stitch cannot assign Boolean body ancestry",
            ));
        }
        let mut candidates = BTreeSet::new();
        for source in l.sources {
            let from = key(&source);
            if !source_keys.contains(&from) {
                return Err(unsupported(
                    "arranged stitch references a missing source handle",
                ));
            }
            // Face->new-rail and rail->new-vertex are construction
            // provenance, not retained topology of the same kind.
            if topology_kind(&source.entity) == topology_kind(&l.output.entity) {
                candidates.insert(from);
            }
        }
        if l.output == output_shell {
            if !candidates.is_empty() {
                return Err(unsupported(
                    "arranged stitch cannot assign Boolean shell ancestry",
                ));
            }
            continue;
        }
        if candidates.len() > 1 {
            return Err(unsupported(
                "arranged patch has ambiguous same-kind source provenance",
            ));
        }
        if let Some(from) = candidates.into_iter().next() {
            same_kind.entry(from).or_default().insert(dest);
        }
    }
    if seen.len() + 1 != output_keys.len() {
        return Err(unsupported(
            "arranged stitch did not account for every output topology handle",
        ));
    }

    let mut preserved = Vec::new();
    let mut split = Vec::new();
    let mut merged = Vec::new();
    for (from, into) in same_kind {
        let from = to_ref(&from);
        if into.len() == 1 {
            // The stable same-kind handle maps 1:1. Its physical selected
            // segment may be a restriction, not byte-identical source data.
            preserved.push(PreservedTopology {
                from,
                to: to_ref(into.first().unwrap()),
            });
        } else {
            split.push(SplitTopology {
                from,
                into: into.iter().map(to_ref).collect(),
            });
        }
    }
    let left_shell = shell_handle(left)?;
    if operation == BooleanOpV2::Difference {
        preserved.push(retain_body(left));
        preserved.push(PreservedTopology {
            from: left_shell,
            to: output_shell,
        });
    } else {
        merged.push(parent_merge(left, right, &output));
        merged.push(MergedTopology {
            from: vec![left_shell, shell_handle(right)?],
            into: output_shell,
        });
    }
    finish_with_splits(
        left,
        right,
        vec![output],
        preserved,
        split,
        merged,
        tolerance,
    )
}

/// A selected *physical* cut can cross an exact common exterior support.
/// For convex stock A and cutter B, let H be one half-space common to both
/// operands. Moving only the cutter's H outward gives H' ⊃ H, and
/// A ∩ B' = A ∩ B because A already satisfies H. The auxiliary extension
/// only lets the existing transverse arrangement establish the real seam;
/// it is not a nudge or an alternate shape generator.
fn difference_at_redundant_support(
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    stock_proof: &CertifiedSolid,
    cutter_proof: &CertifiedSolid,
    tolerance: f64,
) -> R<Option<BooleanResultV2>> {
    let mut shared = None;
    for tool_face in &cutter.faces {
        let outward = outward_support(cutter, &tool_face.id)?;
        for host_face in &stock.faces {
            // Discovery is not permission to classify an approximate contact.
            // The exact dyadic support comparison needs equal offsets and
            // parallel, same-oriented covectors, not a distance band.
            if stock_proof
                .matches_outward_planar_support(&host_face.id, outward)
                .unwrap_or(false)
            {
                if shared.replace((&tool_face.id, outward)).is_some() {
                    return Err(unsupported(
                        "exact coincident difference requires a single redundant cutter support",
                    ));
                }
            }
        }
    }
    let Some((support, original)) = shared else {
        return Ok(None);
    };
    if !cutter_proof.matches_outward_planar_support(support, original)? {
        return Err(unsupported(
            "cutter chart does not prove the common half-space",
        ));
    }
    // Pick a real extension scale from the exact input stock/cutter frame.
    // On a straight prism this makes the former endpoint the midpoint, so
    // ordinary binary64 rails need no 1/3-like reparameterization. This value
    // is only a candidate distance; all geometry and half-spaces are
    // independently recertified below.
    let depth = cutter
        .vertices
        .iter()
        .map(|v| (original.origin - v.position).dot(original.normal))
        .fold(0_f64, f64::max);
    if !depth.is_finite() || depth <= tolerance {
        return Err(unsupported(
            "redundant cutter support has no admissible extension",
        ));
    }
    let extended = edit::offset_face(cutter, support, depth, tolerance)?.body;
    if extended.placement != cutter.placement || keys(&extended) != keys(cutter) {
        return Err(unsupported(
            "auxiliary cutter must retain its placement and every authored topology key",
        ));
    }
    let extended_proof = certify(&extended, tolerance)?;
    let moved = outward_support(&extended, support)?;
    if moved.normal != original.normal
        || !extended_proof.matches_outward_planar_support(support, moved)?
        || extended_proof.classify_face_local(support, original.origin)? != PointLocation::Inside
    {
        return Err(unsupported(
            "extended support does not strictly contain the original half-space",
        ));
    }
    for face in &cutter.faces {
        if &face.id == support {
            continue;
        }
        let old = outward_support(cutter, &face.id)?;
        if !cutter_proof.matches_outward_planar_support(&face.id, old)?
            || !extended_proof.matches_outward_planar_support(&face.id, old)?
        {
            return Err(unsupported(
                "an independent cutter half-space changed during exact extension",
            ));
        }
    }
    for vertex in &stock.vertices {
        if extended_proof.classify_face_local(support, vertex.position)? != PointLocation::Inside {
            return Err(unsupported(
                "the auxiliary support was not strictly separated from the stock",
            ));
        }
    }
    arranged_planar_boolean(
        stock,
        &extended,
        BooleanOpV2::Difference,
        tolerance,
        Some((cutter, support)),
    )
    .map(Some)
}

fn retain_real_tool_sources(
    stitched: &mut StitchedShell,
    original: &BrepBodyV2,
    working: &BrepBodyV2,
    extended_face: &FaceId,
) {
    // Same-kind ancestry must refer to authored geometry, not auxiliary
    // vertices/trims/rails beyond the original cutter. Unshifted faces
    // retain their support ancestry, including real jambs and soffits.
    // An affected source rail that happens to meet the new seam is not
    // claimed as a preserved edge without its own interval proof.
    let edges: BTreeSet<_> = original
        .edges
        .iter()
        .filter(|e| working.edges.contains(e))
        .map(|e| &e.id)
        .collect();
    let uses: BTreeSet<_> = original
        .coedges
        .iter()
        .filter(|c| edges.contains(&c.edge) && working.coedges.contains(c))
        .map(|c| &c.id)
        .collect();
    for l in &mut stitched.lineage {
        l.sources.retain(|r| {
            r.body != original.id
                || match &r.entity {
                    TopologyId::Face(id) => id != extended_face,
                    TopologyId::Edge(id) => edges.contains(id),
                    TopologyId::Coedge(id) => uses.contains(id),
                    TopologyId::Vertex(id) => original
                        .vertices
                        .iter()
                        .any(|v| &v.id == id && working.vertices.contains(v)),
                    TopologyId::Loop(id) => original.loops.iter().any(|l| {
                        &l.id == id
                            && working.loops.contains(l)
                            && l.coedges.iter().all(|c| uses.contains(c))
                    }),
                    _ => false,
                }
        });
    }
}

fn arranged_planar_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    tolerance: f64,
    original_tool: Option<(&BrepBodyV2, &FaceId)>,
) -> R<BooleanResultV2> {
    let first =
        arranged_planar_boolean_mode(left, right, operation, tolerance, original_tool, false);
    // Metric coordinates only address a failed exact linear parameter
    // transfer; no other geometry, topology or resource error is rescued.
    let parameter_failure = first
        .as_ref()
        .err()
        .is_some_and(super::trim_split::is_parameter_failure);
    let cardinal_axis = |a: tomo_geom::Vec3| {
        let xyz = [a.x, a.y, a.z];
        xyz.iter().filter(|x| **x == 0.).count() == 2 && xyz.iter().any(|x| x.abs() == 1.)
    };
    let cardinal = |b: &BrepBodyV2| {
        b.faces.iter().all(|f|
        matches!(f.surface,Surface3D::Plane{frame} if [frame.x_axis,frame.y_axis,frame.normal].into_iter().all(cardinal_axis))
    )
    };
    if parameter_failure && cardinal(left) && cardinal(right) {
        if let Ok(result) =
            arranged_planar_boolean_mode(left, right, operation, tolerance, original_tool, true)
        {
            return Ok(result);
        }
    }
    first
}
fn arranged_planar_boolean_mode(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    tolerance: f64,
    original_tool: Option<(&BrepBodyV2, &FaceId)>,
    metric: bool,
) -> R<BooleanResultV2> {
    // Canonical identity for newly stitched commutative operations. The
    // existing single-cut identity fast path retains its source convention.
    let (left, right) = if operation != BooleanOpV2::Difference && right.id < left.id {
        (right, left)
    } else {
        (left, right)
    };
    let mut budget = (0, 0);
    let a = arrange_side(left, right, tolerance, &mut budget, metric)?;
    let b = arrange_side(right, left, tolerance, &mut budget, metric)?;
    // Empty output or a pure unchanged operand here is not a certificate of
    // disjointness/containment. Those simpler cases have separate strict
    // proofs; this lane requires actual transverse material on both sides.
    let crosses = |patches: &[ArrangementPatch]| {
        patches
            .iter()
            .any(|p| matches!(p.location, FragmentLocation::InsideAll))
            && patches
                .iter()
                .any(|p| matches!(p.location, FragmentLocation::OutsideAtLeastOne { .. }))
    };
    if !crosses(&a) || !crosses(&b) {
        return Err(unsupported(
            "no certified transverse face arrangement on both operands",
        ));
    }
    let selected = a
        .iter()
        .map(|p| (true, p))
        .chain(b.iter().map(|p| (false, p)))
        .filter_map(|(left_side, p)| {
            choose_face(operation, left_side, p).map(|sense| SelectedConvexFragment {
                fragment: &p.fragment,
                sense,
            })
        })
        .collect::<Vec<_>>();
    let assembled = stitch_convex_fragments(left.id.clone(), left.placement, &selected, tolerance)?;
    if operation == BooleanOpV2::Intersection {
        // A convex input intersection is convex. Strong exact output
        // certification catches changed charts, partial rings and unintended
        // angular/linear replacements, not merely loose endpoint validity.
        certify(&assembled.stitched.body, tolerance)?;
    }
    // U/D may be genuinely nonconvex. The exact selected convex patches
    // and paired signed rails certify the partition; finish additionally
    // applies native embedded-closed planar shell validation.
    let mut stitched = assembled.stitched;
    let lineage_right = if let Some((tool, extended_face)) = original_tool {
        retain_real_tool_sources(&mut stitched, tool, right, extended_face);
        tool
    } else {
        right
    };
    finish_arranged(left, lineage_right, operation, stitched, tolerance)
}

// This only selects a candidate wall; the solid classifier still proves
// there is exactly one real capped cylinder, its actual rails and seam, and
// the native axial chart. No analytic result is dispatched by face ID text.
fn axis_wall(body: &BrepBodyV2) -> Option<&Face> {
    let mut walls = body
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Cylinder { .. }));
    let first = walls.next()?;
    walls.next().is_none().then_some(first)
}

fn face_handle(body: &BrepBodyV2, face: &FaceId) -> TopologyRef {
    TopologyRef {
        body: body.id.clone(),
        entity: TopologyId::Face(face.clone()),
    }
}

/// The finite cutter certificate proves all competing halfspaces contain the
/// entire cylinder. A circular section in an infinite support alone is not
/// evidence that the finite cutter disk covers the real wall.
fn cylinder_single_cut(
    source: &BrepBodyV2,
    wall: &Face,
    cutter: &BrepBodyV2,
    keep_inside: bool,
    tolerance: f64,
) -> R<BooleanResultV2> {
    let source_proof = CertifiedSolid::from_body(source, tolerance)?;
    let cutter_proof = CertifiedSolid::for_finite_cylinder_cutter(cutter, tolerance)?;
    let cylinder_owner = face_handle(source, &wall.id);
    let mut found = None;
    let mut uncertain = None;
    for f in &cutter.faces {
        let branches = match intersect_supports(source, &wall.id, cutter, &f.id) {
            Ok(SupportIntersection::Transverse(branches)) => branches,
            Ok(_)
            | Err(BrepV2Error::UnsupportedGeometry { .. })
            | Err(BrepV2Error::UnsupportedDegeneracy { .. }) => continue,
            Err(e) => return Err(e),
        };
        let [branch] = branches.as_slice() else {
            continue;
        };
        let cutter_owner = face_handle(cutter, &f.id);
        if branch.charts[0].owner != cylinder_owner || branch.charts[1].owner != cutter_owner {
            return Err(unsupported(
                "SSI returned a circle with unexpected face ownership",
            ));
        }
        let SsiCurve::Conic {
            kind: SsiConicKind::Circle,
            ..
        } = branch.curve
        else {
            continue;
        };
        let SsiParameterMap::CylinderAngular { axial: [v, 0., 0.] } = branch.charts[0].map else {
            continue;
        };
        if !matches!(branch.charts[1].map, SsiParameterMap::Plane(_)) {
            return Err(unsupported(
                "SSI did not retain the finite tool face plane chart",
            ));
        }
        match source_proof.certify_cylinder_cut_by_convex(&wall.id, &cutter_proof, &f.id, v) {
            Ok(admission) => {
                if found
                    .replace((branch.clone(), cutter_owner, admission))
                    .is_some()
                {
                    return Err(unsupported("more than one certified axial cylinder cut"));
                }
            }
            Err(e @ BrepV2Error::UnsupportedDegeneracy { .. }) => {
                uncertain.get_or_insert(e);
            }
            Err(BrepV2Error::UnsupportedGeometry { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    let Some((branch, cutter_owner, admission)) = found else {
        return Err(uncertain.unwrap_or_else(|| {
            unsupported(
                "cylinder needs one interior finite circular cut with every other tool plane clear",
            )
        }));
    };

    let keep_lower = keep_inside == admission.outward_increases_v();
    let split = split_cylinder_wall(source, &wall.id, &branch, 0, tolerance)?;
    if split.section.plane_owner() != &cutter_owner || split.section.axial() != admission.cut_v() {
        return Err(unsupported("cylinder trim disagrees with finite admission"));
    }
    let cap_id = FaceId(unused_prefix(
        source,
        "cylinder-cut",
        &format!(
            "{}:{}:{}",
            cutter.id.0.len(),
            cutter.id.0,
            raw_id(&cutter_owner.entity)
        ),
    ));
    let stitched = stitch_axis_cylinder_cut(
        source,
        cutter,
        &split,
        keep_lower,
        cap_id.clone(),
        tolerance,
    )?;
    let kept = stitched.body;
    let cap = face_handle(&kept, &cap_id);
    let limits = admission.axial_range();
    let selected_range = if keep_lower {
        ParameterRange {
            min: limits.min,
            max: admission.cut_v(),
        }
    } else {
        ParameterRange {
            min: admission.cut_v(),
            max: limits.max,
        }
    };
    let saved_cap = &admission.caps()[usize::from(!keep_lower)];
    if kept.id != source.id
        || kept.placement != source.placement
        || !kept
            .faces
            .iter()
            .any(|f| f.id == wall.id && f.domain.v == selected_range && f.surface == wall.surface)
        || !kept
            .faces
            .iter()
            .any(|f| &f.id == saved_cap && source.faces.contains(f))
    {
        return Err(unsupported(
            "stitched cylinder changed an exact retained chart or selected side",
        ));
    }
    // Enforce the exact native circle, cap, and seam ownership contract on
    // the output too, not merely toleranced validity of its vertices.
    CertifiedSolid::from_body(&kept, tolerance)?;

    let mut preserved = Vec::new();
    let mut cap_linked = false;
    for row in stitched.lineage {
        // A created intersection rail can reference two higher-dimensional
        // source faces. Those are rich construction provenance, not identity
        // of the new rail; only actual like-kind ancestry enters Evolution.
        let mut same_kind = row.sources.iter().filter(|r| {
            std::mem::discriminant(&r.entity) == std::mem::discriminant(&row.output.entity)
        });
        if let Some(from) = same_kind.next() {
            if same_kind.next().is_some() {
                return Err(unsupported(
                    "cylinder stitch supplied ambiguous retained ancestry",
                ));
            }
            if row.output == cap {
                if from != &cutter_owner {
                    return Err(unsupported(
                        "cylinder cap does not descend from the actual cutter face",
                    ));
                }
                cap_linked = true;
            } else if from.body != source.id {
                return Err(unsupported(
                    "cylinder stitch attributed an unrelated retained handle to the cutter",
                ));
            }
            preserved.push(PreservedTopology {
                from: from.clone(),
                to: row.output,
            });
        }
    }
    if !cap_linked {
        return Err(unsupported(
            "cylinder cap lacks owned finite-cutter ancestry",
        ));
    }
    let merged = if keep_inside {
        vec![parent_merge(source, cutter, &kept)]
    } else {
        preserved.push(retain_body(source));
        Vec::new()
    };
    finish(source, cutter, vec![kept], preserved, merged, tolerance)
}

/// Return an exact identity when the existing mixed-support world-space
/// enclosure proof separates the original operands. No rebase is needed:
/// identity retains the full authored records and ancestry.
pub(in crate::brep::v2) fn try_mixed_separated_identity(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    tolerance: f64,
) -> R<Option<BooleanResultV2>> {
    if left.id == right.id
        || !super::mixed_separation::certify_mixed_separation(left, right, tolerance)?
    {
        return Ok(None);
    }
    match operation {
        BooleanOpV2::Union => identity(left, right, &[left, right], tolerance),
        BooleanOpV2::Intersection => identity(left, right, &[], tolerance),
        BooleanOpV2::Difference => identity(left, right, &[left], tolerance),
    }.map(Some)
}

/// Boolean operations over a common body-local frame. Certified strict
/// separation/containment support all three operations. A single transverse
/// supporting plane supports Intersection and Difference when every other
/// opposing support contains the complete source hull. A full interior
/// circle or oblique ellipse in a certified finite convex planar tool
/// supports cylinder Intersection and cylinder-minus-tool Difference.
/// Tangencies, support
/// uncertified coincidence and unresolved arrangements are refused. Transverse planar
/// U/I/D additionally require a complete exact closed face partition.
pub fn boolean_op(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    tolerance: f64,
) -> R<BooleanResultV2> {
    use BooleanOpV2::{Difference, Intersection, Union};
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(input_error(
            "tolerance",
            "expected a finite positive length",
        ));
    }
    if left.id == right.id {
        return Err(input_error(
            "body_id",
            "operands need distinct stable BodyIds",
        ));
    }
    if super::super::section_sweep::factored(left) || super::super::section_sweep::factored(right) {
        // Strict separation uses the exact factored enclosure and retains
        // the original law. No material intersection solver below has a
        // homogeneous factored chart input; its Cartesian display view
        // must not enter the arrangement.
        return try_mixed_separated_identity(left, right, operation, tolerance)?
            .ok_or_else(|| unsupported("overlapping factored SectionSweep requires a rational intersection arrangement"));
    }
    if let Some(result) = super::axial_slice::try_boolean(left, right, operation, tolerance) {
        return result;
    }
    if let Some(result) = super::level_graph_cone::try_boolean(left, right, operation, tolerance) {
        return result;
    }
    if let Some(result) = try_mixed_separated_identity(left, right, operation, tolerance)? {
        return Ok(result);
    }
    if let Some(result) = super::level_graph_cylinder::try_boolean(left, right, operation, tolerance) {
        return result;
    }
    if let Some(result) = super::height_partition::try_boolean(left, right, operation, tolerance) {
        return result;
    }
    if operation != Union
        && super::mixed_separation::certify_curved_disjoint_interiors(left, right, tolerance)?
    {
        return if operation == Intersection {
            identity(left, right, &[], tolerance)
        } else {
            identity(left, right, &[left], tolerance)
        };
    }
    if left.placement != right.placement {
        return Err(unsupported(
            "operands do not have a common exact rigid placement",
        ));
    }
    if operation == Difference {
        if let Some(result) = super::curved_through_opening::try_difference(left, right, tolerance) {
            return result;
        }
    }
    match (axis_wall(left), axis_wall(right)) {
        (Some(wall), None) if operation == Intersection || operation == Difference => {
            if let Some(cut) = super::oblique_cylinder::try_cut(left, wall, right, operation == Intersection, tolerance) {
                return cut;
            }
            return cylinder_single_cut(left, wall, right, operation == Intersection, tolerance);
        }
        (None, Some(wall)) if operation == Intersection => {
            if let Some(cut) = super::oblique_cylinder::try_cut(right, wall, left, true, tolerance) {
                return cut;
            }
            return cylinder_single_cut(right, wall, left, true, tolerance);
        }
        (Some(_), _) | (_, Some(_)) => {
            return Err(unsupported("cylinder Boolean requires a certified Intersection or cylinder-minus-tool Difference cut"));
        }
        (None, None) => {}
    }
    let a = certify(left, tolerance)?;
    let b = certify(right, tolerance)?;
    // The existence of either certified separating face suffices; an
    // unresolved candidate direction is not evidence of overlap.
    if a.strictly_separates(&b).unwrap_or(false) || b.strictly_separates(&a).unwrap_or(false) {
        return match operation {
            Union => identity(left, right, &[left, right], tolerance),
            Intersection => identity(left, right, &[], tolerance),
            Difference => identity(left, right, &[left], tolerance),
        };
    }
    let lr = relation(left, right, &b);
    let rl = relation(right, left, &a);
    if matches!(lr, Relation::StrictlyInside) {
        return match operation {
            Union => identity(left, right, &[right], tolerance),
            Intersection => identity(left, right, &[left], tolerance),
            Difference => identity(left, right, &[], tolerance),
        };
    }
    if matches!(rl, Relation::StrictlyInside) {
        return match operation {
            Union => identity(left, right, &[left], tolerance),
            Intersection => identity(left, right, &[right], tolerance),
            Difference => void_difference(left, right, tolerance),
        };
    }
    match (operation, lr, rl) {
        (Intersection, Relation::SingleCut(f), _) => {
            single_cut(left, right, &b, &f, true, tolerance)
        }
        (Intersection, _, Relation::SingleCut(f)) => {
            single_cut(right, left, &a, &f, true, tolerance)
        }
        (Difference, Relation::SingleCut(f), _) => {
            single_cut(left, right, &b, &f, false, tolerance)
        }
        _ => {
            let result = match arranged_planar_boolean(left, right, operation, tolerance, None) {
                Err(error @ BrepV2Error::UnsupportedGeometry { .. }) if operation == Difference => {
                    match difference_at_redundant_support(left, right, &a, &b, tolerance) {
                        Ok(Some(out)) => Ok(out),
                        Ok(None) => Err(error),
                        Err(proof_error) => Err(proof_error),
                    }
                }
                other => other,
            };
            result.map_err(|error| match error {
                BrepV2Error::UnsupportedGeometry { operation, reason } if operation != OP => {
                    unsupported(&format!("{operation}: {reason}"))
                }
                other => other,
            })
        }
    }
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
