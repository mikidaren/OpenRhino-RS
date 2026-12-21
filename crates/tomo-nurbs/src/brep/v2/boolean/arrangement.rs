//! Exact, bounded arrangement of one owned convex planar face against
//! selected half-spaces of an actual certified convex peer solid.
//! This classifies whole 2D fragments; it does not choose Boolean material,
//! stitch shells, join rails, or add collinear vertices.
use super::super::*;
use super::classify::{CertifiedSolid, PointLocation};
use super::ssi_analytic::{
    intersect_supports, SsiCurve, SsiParameterMap, SsiPlaneMap, SupportIntersection,
};
use super::trim_split::{
    split_convex_planar_fragment, ConvexPlanarFragment, PlanarLineTrace, SectionKey, TrimSplit,
};
use std::collections::BTreeSet;

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean.planar_arrangement";

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn unresolved(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn invalid(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrangementLimits {
    pub supports: usize,
    pub fragments: usize,
    pub boundary_uses: usize,
}
impl Default for ArrangementLimits {
    fn default() -> Self {
        Self {
            supports: 32,
            fragments: 64,
            boundary_uses: 1024,
        }
    }
}
impl ArrangementLimits {
    fn check(self) -> R<()> {
        if !(1..=64).contains(&self.supports)
            || !(1..=256).contains(&self.fragments)
            || !(3..=4096).contains(&self.boundary_uses)
        {
            return Err(invalid(
                "arrangement_limits",
                "expected bounded nonzero support, fragment, and use limits",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalfSpaceSide {
    Inside,
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalfSpaceEvidence {
    pub support: TopologyRef,
    pub side: HalfSpaceSide,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FragmentLocation {
    InsideAll,
    OutsideAtLeastOne { witness: TopologyRef },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrangementPatch {
    pub fragment: ConvexPlanarFragment,
    /// One closed-half-space proof per original opposing support in order.
    /// A contact vertex is allowed only with exact chart evidence.
    pub evidence: Vec<HalfSpaceEvidence>,
    pub location: FragmentLocation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceArrangement {
    pub source: TopologyRef,
    pub support_order: Vec<TopologyRef>,
    pub patches: Vec<ArrangementPatch>,
}

enum ConstraintKind {
    Parallel,
    Across {
        trace: PlanarLineTrace,
        peer_map: SsiPlaneMap,
    },
}
struct Constraint {
    peer: TopologyRef,
    kind: ConstraintKind,
}
impl Constraint {
    fn source(source: &BrepBodyV2, face: &FaceId, peer: &BrepBodyV2, support: &FaceId) -> R<Self> {
        let own = TopologyRef {
            body: source.id.clone(),
            entity: TopologyId::Face(face.clone()),
        };
        let other = TopologyRef {
            body: peer.id.clone(),
            entity: TopologyId::Face(support.clone()),
        };
        // Always ask SSI in the same body-qualified order, even while
        // arranging the other operand. Both uses then retain one raw
        // section key, origin, direction, and absolute t parameterization.
        let source_first = (&own.body, &own.entity) < (&other.body, &other.entity);
        let result = if source_first {
            intersect_supports(source, face, peer, support)?
        } else {
            intersect_supports(peer, support, source, face)?
        };
        let kind = match result {
            SupportIntersection::Disjoint => ConstraintKind::Parallel,
            SupportIntersection::Coincident => {
                return Err(unsupported(
                    "coincident source and opposing supports cannot enter this arrangement",
                ));
            }
            SupportIntersection::Tangent(_) => {
                return Err(unresolved(
                    "tangent supports cannot enter the convex planar arrangement",
                ));
            }
            SupportIntersection::Transverse(mut branches) => {
                if branches.len() != 1 {
                    return Err(unsupported(
                        "expected exactly one transverse plane/plane SSI line",
                    ));
                }
                let branch = branches.pop().unwrap();
                let i = usize::from(!source_first);
                if branch.charts[i].owner != own || branch.charts[1 - i].owner != other {
                    return Err(unsupported(
                        "SSI chart owners differ from the two actual supports",
                    ));
                }
                let SsiCurve::Line { origin, direction } = branch.curve else {
                    return Err(unsupported(
                        "arrangement requires the exact plane/plane line",
                    ));
                };
                let SsiParameterMap::Plane(peer_map) = branch.charts[1 - i].map else {
                    return Err(unsupported(
                        "opposing SSI owner has no authored plane chart",
                    ));
                };
                let uv = branch.plane_line_map(i)?;
                ConstraintKind::Across {
                    trace: PlanarLineTrace {
                        key: SectionKey {
                            first: branch.charts[0].owner.clone(),
                            second: branch.charts[1].owner.clone(),
                            branch: 0,
                        },
                        owner: own,
                        origin,
                        direction,
                        uv_origin: uv.origin,
                        uv_direction: uv.direction,
                    },
                    peer_map,
                }
            }
        };
        Ok(Self { peer: other, kind })
    }

    fn side(&self, solid: &CertifiedSolid, p: &ConvexPlanarFragment) -> R<HalfSpaceSide> {
        let TopologyId::Face(id) = &self.peer.entity else {
            unreachable!("certified support owner")
        };
        let mut inside = false;
        let mut outside = false;
        for c in p.uses() {
            let point = c.start.point;
            match solid.classify_face_local(id, point)? {
                PointLocation::Inside => inside = true,
                PointLocation::Outside => outside = true,
                PointLocation::Boundary => {
                    // The classifier's boundary is a *metric band*, not an
                    // exact sign. Confirm real contact from the SSI plane
                    // chart or refuse; never silently count a nearby corner
                    // as coplanar or assign it to the favorable half-space.
                    let ConstraintKind::Across { peer_map, .. } = &self.kind else {
                        return Err(unresolved(
                            "parallel support lies within the fragment contact band",
                        ));
                    };
                    if peer_map.exact_uv(point).is_err() {
                        return Err(unresolved(
                            "boundary band does not prove exact contact in the opposing chart",
                        ));
                    }
                }
            }
        }
        // Affine covectors attain their extrema at convex patch vertices.
        // One strict sign plus only proven boundary points certifies the
        // entire patch, not just its centroid or a sampled interior point.
        match (inside, outside) {
            (true, false) => Ok(HalfSpaceSide::Inside),
            (false, true) => Ok(HalfSpaceSide::Outside),
            (false, false) => Err(unresolved(
                "fragment lies wholly on an unresolved opposing support",
            )),
            (true, true) => Err(unresolved(
                "fragment still straddles an opposing support after splitting",
            )),
        }
    }
}

fn push_bounded(
    next: &mut Vec<ArrangementPatch>,
    previous: &ArrangementPatch,
    fragment: ConvexPlanarFragment,
    support: &TopologyRef,
    side: HalfSpaceSide,
    total_uses: &mut usize,
    limits: ArrangementLimits,
) -> R<()> {
    let total = total_uses
        .checked_add(fragment.uses().len())
        .ok_or_else(|| unresolved("arrangement exceeded the boundary-use budget"))?;
    if next.len() >= limits.fragments || total > limits.boundary_uses {
        return Err(unresolved(
            "arrangement exceeded the fragment or boundary-use budget",
        ));
    }
    *total_uses = total;
    let mut evidence = previous.evidence.clone();
    evidence.push(HalfSpaceEvidence {
        support: support.clone(),
        side,
    });
    let location =
        if side == HalfSpaceSide::Outside && previous.location == FragmentLocation::InsideAll {
            FragmentLocation::OutsideAtLeastOne {
                witness: support.clone(),
            }
        } else {
            previous.location.clone()
        };
    next.push(ArrangementPatch {
        fragment,
        evidence,
        location,
    });
    Ok(())
}

/// Partition the selected source face by actual named peer supports.
/// Both bodies keep their own author topology and a common rigid placement.
/// `InsideAll` refers to the named half-spaces; equality with peer material
/// requires that the full peer support set was requested.
pub fn arrange_convex_planar_face(
    source: &BrepBodyV2,
    face: &FaceId,
    peer: &BrepBodyV2,
    supports: &[FaceId],
    tolerance: f64,
    limits: ArrangementLimits,
) -> R<FaceArrangement> {
    arrange_convex_planar_face_mode(source, face, peer, supports, tolerance, limits, false)
}
pub(super) fn arrange_convex_planar_face_mode(
    source: &BrepBodyV2,
    face: &FaceId,
    peer: &BrepBodyV2,
    supports: &[FaceId],
    tolerance: f64,
    limits: ArrangementLimits,
    metric: bool,
) -> R<FaceArrangement> {
    limits.check()?;
    if source.id == peer.id || source.placement != peer.placement {
        return Err(unsupported(
            "requires distinct body owners at the same exact rigid placement",
        ));
    }
    if supports.is_empty() {
        return Err(invalid(
            "supports",
            "expected at least one authored opposing support",
        ));
    }
    if supports.len() > limits.supports {
        return Err(unresolved("arrangement exceeded the support budget"));
    }
    let ids: BTreeSet<_> = supports.iter().collect();
    if ids.len() != supports.len() {
        return Err(invalid("supports", "duplicate opposing face identifier"));
    }
    if peer
        .faces
        .iter()
        .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
    {
        return Err(unsupported(
            "the opposing convex solid must have only planar supports",
        ));
    }
    let solid = CertifiedSolid::from_body(peer, tolerance)?;
    let base = if metric {
        ConvexPlanarFragment::from_body_metric(source, face, tolerance)?
    } else {
        ConvexPlanarFragment::from_body(source, face, tolerance)?
    };
    if base.uses().len() > limits.boundary_uses {
        return Err(unresolved("arrangement exceeded the boundary-use budget"));
    }
    let owner = base.owner().clone();
    let constraints = ids
        .into_iter()
        .map(|id| Constraint::source(source, face, peer, id))
        .collect::<R<Vec<_>>>()?;
    let mut patches = vec![ArrangementPatch {
        fragment: base,
        evidence: vec![],
        location: FragmentLocation::InsideAll,
    }];
    for constraint in &constraints {
        let mut next = vec![];
        let mut total_uses = 0;
        for patch in patches {
            let result = match &constraint.kind {
                ConstraintKind::Across { trace, .. } => Some(split_convex_planar_fragment(
                    &patch.fragment,
                    trace,
                    tolerance,
                )?),
                ConstraintKind::Parallel => None,
            };
            match result {
                Some(TrimSplit::Across { left, right, .. }) => {
                    let l = constraint.side(&solid, &left)?;
                    let r = constraint.side(&solid, &right)?;
                    let (inside, outside) = match (l, r) {
                        (HalfSpaceSide::Inside, HalfSpaceSide::Outside) => (left, right),
                        (HalfSpaceSide::Outside, HalfSpaceSide::Inside) => (right, left),
                        _ => {
                            return Err(unresolved(
                                "the two SSI fragments do not realize opposite half-spaces",
                            ))
                        }
                    };
                    for (fragment, side) in [
                        (inside, HalfSpaceSide::Inside),
                        (outside, HalfSpaceSide::Outside),
                    ] {
                        push_bounded(
                            &mut next,
                            &patch,
                            fragment,
                            &constraint.peer,
                            side,
                            &mut total_uses,
                            limits,
                        )?;
                    }
                }
                Some(TrimSplit::OneSide(_)) | None => {
                    let side = constraint.side(&solid, &patch.fragment)?;
                    push_bounded(
                        &mut next,
                        &patch,
                        patch.fragment.clone(),
                        &constraint.peer,
                        side,
                        &mut total_uses,
                        limits,
                    )?;
                }
            }
        }
        patches = next;
    }
    // Recheck all original supports on the final descendants. No stale
    // branch annotation, accidental opposite-plane label, or geometric
    // movement introduced by later trimming is allowed to go unnoticed.
    for patch in &patches {
        for (constraint, evidence) in constraints.iter().zip(&patch.evidence) {
            if constraint.peer != evidence.support
                || constraint.side(&solid, &patch.fragment)? != evidence.side
            {
                return Err(unresolved(
                    "an arrangement descendant does not retain an earlier half-space proof",
                ));
            }
        }
    }
    Ok(FaceArrangement {
        source: owner,
        support_order: constraints.into_iter().map(|c| c.peer).collect(),
        patches,
    })
}

#[cfg(test)]
#[path = "arrangement_tests.rs"]
mod tests;
