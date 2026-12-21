//! Independently authored inner and outer miter supports for one sealed cavity.
//! The source is a strictly convex closed plane/line B-Rep with a stable
//! trihedral support graph at affected vertices. Both hulls are constructed
//! independently; a rounded offset, welded hull or mesh is never substituted.
use super::{certify, upper};
use crate::brep::v2::{
    boolean::ops::void_difference,
    edit::{displaced_supports, frame, normal, parameter, same_ids, unstable, EditedBody, Graph},
    validate, BodyId, BrepBodyV2, BrepV2Error, FaceId, Orientation, ShellId, ShellKind, TopologyId,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

const OP: &str = "shell_solid_between";
type R<T> = Result<T, BrepV2Error>;

/// Normal distances in model metres, measured from the same authored face.
/// Use a zero for a side that should retain its original support. The cavity
/// support moves inwards by `inward`; the material support moves outwards by
/// `outward`. These are not signed distances, radii, or centroid scale factors.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ShellSupportDistancesV2 {
    pub face: FaceId,
    pub inward: f64,
    pub outward: f64,
}

impl<'de> serde::Deserialize<'de> for ShellSupportDistancesV2 {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Row {
            face: FaceId,
            inward: f64,
            outward: f64,
        }
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = ShellSupportDistancesV2;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named inner/outer shell support row")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                m: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let Row {
                    face,
                    inward,
                    outward,
                } = serde::Deserialize::deserialize(MapAccessDeserializer::new(m))?;
                Ok(ShellSupportDistancesV2 {
                    face,
                    inward,
                    outward,
                })
            }
        }
        d.deserialize_map(Named)
    }
}

fn check_thickness(inward: f64, outward: f64, tolerance: f64) -> R<()> {
    for (field, d) in [("inward", inward), ("outward", outward)] {
        if !d.is_finite() || d < 0. || (d != 0. && d <= tolerance) {
            return Err(parameter(
                field,
                "expected zero or a finite nonnegative distance greater than tolerance",
            ));
        }
    }
    let sum = inward + outward;
    if !sum.is_finite() || sum.next_down() <= tolerance {
        return Err(parameter(
            "support_thickness",
            "each support pair must leave representable wall thickness greater than tolerance",
        ));
    }
    Ok(())
}

// A support solve retains two candidate hulls and certifies face/vertex pairs.
// For one convex polyhedron each vertex has degree >= 3, hence Euler gives
// E <= 3F-6 and V <= 2F-4. A source has one loop per face and two
// coedges per edge; don't allocate edit graphs beyond this operation budget.
const MAX_SUPPORT_PLANES: usize = 256;
const MAX_SUPPORT_EDGES: usize = 3 * MAX_SUPPORT_PLANES - 6;

fn within_source_budget([shells, faces, loops, edges, coedges, vertices]: [usize; 6]) -> bool {
    shells == 1
        && faces <= MAX_SUPPORT_PLANES
        && loops <= MAX_SUPPORT_PLANES
        && edges <= MAX_SUPPORT_EDGES
        && coedges <= 2 * MAX_SUPPORT_EDGES
        && vertices <= 2 * MAX_SUPPORT_PLANES - 4
}

fn check_source_budget(body: &BrepBodyV2) -> R<()> {
    if !within_source_budget([
        body.shells.len(),
        body.faces.len(),
        body.loops.len(),
        body.edges.len(),
        body.coedges.len(),
        body.vertices.len(),
    ]) || body.shells[0].faces.len() > MAX_SUPPORT_PLANES
        || body
            .loops
            .iter()
            .map(|ring| ring.coedges.len())
            .fold(0usize, usize::saturating_add)
            > 2 * MAX_SUPPORT_EDGES
        || body
            .faces
            .iter()
            .map(|face| face.inner_loops.len())
            .fold(0usize, usize::saturating_add)
            > MAX_SUPPORT_PLANES
    {
        return Err(parameter(
            "source",
            "miter shell solve requires one convex shell within the 256-support budget",
        ));
    }
    Ok(())
}

/// Move every inner and outer support by its respective uniform distance.
/// This is the uniform convenience form of [`shell_solid_with_supports`].
pub fn shell_solid_between(
    body: &BrepBodyV2,
    void_shell: ShellId,
    inward: f64,
    outward: f64,
    tolerance: f64,
) -> R<EditedBody> {
    check_source_budget(body)?;
    apply(body, void_shell, tolerance, |_| Ok((inward, outward)))
}

/// Seal a cavity with a complete set of independently authored face pairs.
/// Every source face must occur exactly once; input order is immaterial.
/// Original body, outer-shell, face, edge and vertex IDs still own the
/// external geometry. The caller supplies a fresh inner-shell ID and the
/// cavity's sub-topology receives new body-qualified IDs.
///
/// Both outputs must preserve the original convex support incidence. Open
/// rims, nonconvex/curved sources, nonrepresentable intersections, topology
/// changes and wall contact at tolerance are refused rather than repaired.
pub fn shell_solid_with_supports(
    body: &BrepBodyV2,
    void_shell: ShellId,
    supports: &[ShellSupportDistancesV2],
    tolerance: f64,
) -> R<EditedBody> {
    check_source_budget(body)?;
    let by_face = support_map(body, supports)?;
    apply(body, void_shell, tolerance, |id| {
        by_face
            .get(id)
            .copied()
            .ok_or_else(|| parameter("supports", "missing source face"))
    })
}

/// Hollow a certified convex planar body through planar faces while independently moving each retained inward/outward support.
/// A selected face has (0, 0) authored distances: its aperture stays on the
/// original shared plane and one annular rim replaces its filled cap.
/// Adjacent apertures share rails. A fully stationary trihedral corner
/// may be removed only when both hulls have exactly coincident source vertices.
pub fn shell_solid_with_supports_and_openings(
    body: &BrepBodyV2,
    opening_faces: &[FaceId],
    supports: &[ShellSupportDistancesV2],
    tolerance: f64,
) -> R<EditedBody> {
    check_source_budget(body)?;
    if opening_faces.is_empty() || opening_faces.len() >= body.faces.len() {
        return Err(parameter(
            "opening_faces",
            "select some but not all source faces",
        ));
    }
    let openings: BTreeSet<_> = opening_faces.iter().cloned().collect();
    if openings.len() != opening_faces.len() {
        return Err(parameter("opening_faces", "duplicate opening face"));
    }
    let by_face = support_map(body, supports)?;
    if let Some(id) = openings.iter().find(|id| !by_face.contains_key(*id)) {
        return Err(BrepV2Error::MissingReference(TopologyId::Face(id.clone())));
    }
    let (outer, inner) = prepare_hulls(body, tolerance, &openings, |id| {
        by_face
            .get(id)
            .copied()
            .ok_or_else(|| parameter("supports", "missing source face"))
    })?;
    crate::brep::v2::fillet::shell_openings::sew_prepared_openings(
        &outer, inner, &openings, tolerance,
    )
}

fn support_map<'a>(
    body: &BrepBodyV2,
    supports: &'a [ShellSupportDistancesV2],
) -> R<BTreeMap<&'a FaceId, (f64, f64)>> {
    if supports.len() != body.faces.len() {
        return Err(parameter(
            "supports",
            "expected exactly one row for each source face",
        ));
    }
    let faces: BTreeSet<_> = body.faces.iter().map(|f| &f.id).collect();
    let mut by_face = BTreeMap::new();
    for row in supports {
        if !faces.contains(&row.face) {
            return Err(BrepV2Error::MissingReference(TopologyId::Face(
                row.face.clone(),
            )));
        }
        if by_face
            .insert(&row.face, (row.inward, row.outward))
            .is_some()
        {
            return Err(parameter("supports", "duplicate source face"));
        }
    }
    Ok(by_face)
}

fn apply(
    body: &BrepBodyV2,
    void_shell: ShellId,
    tolerance: f64,
    authored: impl Fn(&FaceId) -> R<(f64, f64)>,
) -> R<EditedBody> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(parameter("tolerance", "expected a finite positive length"));
    }
    if void_shell.0.trim().is_empty()
        || void_shell.0 == body.id.0
        || body.shells.iter().any(|s| s.id == void_shell)
    {
        return Err(parameter("void_shell", "reserve a fresh nonempty shell ID"));
    }

    let (outer, mut inner) = prepare_hulls(body, tolerance, &BTreeSet::new(), authored)?;

    // Every vertex of a certified convex cavity must lie strictly in each
    // inward halfspace of the outer hull. This is also a whole-cavity lower
    // bound on wall clearance, not merely a corresponding-face sample.
    // Outward-round each residual so touching or uncertain ligaments fail.
    for face in &outer.faces {
        let origin = frame(face, OP)?.origin;
        let n = normal(face, OP)?;
        for vertex in &inner.vertices {
            let hi = upper(origin, n, vertex.position);
            if !hi.is_finite() || hi >= -tolerance {
                return Err(unstable(
                    OP,
                    "cannot certify strict cavity-to-wall clearance",
                ));
            }
        }
    }

    // Only a local namespace seed: the synthetic inner body ID never becomes
    // an entity, undo record, or ancestor in the returned evolution.
    inner.id = BodyId(void_shell.0.clone());
    let sewn = void_difference(&outer, &inner, tolerance)?;
    let [mut result]: [_; 1] = sewn
        .bodies
        .try_into()
        .map_err(|_| unstable(OP, "strict nesting must produce exactly one body"))?;
    let [outside, cavity] = result.shells.as_mut_slice() else {
        return Err(unstable(
            OP,
            "strict nesting must produce two closed shells",
        ));
    };
    if outside.kind != ShellKind::Outer || cavity.kind != ShellKind::Void {
        return Err(unstable(
            OP,
            "outside and cavity orientations do not match their roles",
        ));
    }
    cavity.id = void_shell;
    validate::validate(&result, tolerance)?;

    let mut evolution = same_ids(body);
    let original: BTreeSet<_> = evolution
        .preserved
        .iter()
        .map(|link| &link.to.entity)
        .collect();
    evolution.created = same_ids(&result)
        .preserved
        .into_iter()
        .map(|link| link.to)
        .filter(|key| !original.contains(&key.entity))
        .collect();
    Ok(EditedBody {
        body: result,
        evolution,
    })
}

fn prepare_hulls(
    body: &BrepBodyV2,
    tolerance: f64,
    openings: &BTreeSet<FaceId>,
    authored: impl Fn(&FaceId) -> R<(f64, f64)>,
) -> R<(BrepBodyV2, BrepBodyV2)> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(parameter("tolerance", "expected a finite positive length"));
    }
    let mut inner_shifts = BTreeMap::new();
    let mut outer_shifts = BTreeMap::new();
    for face in &body.faces {
        let (inward, outward) = authored(&face.id)?;
        if openings.contains(&face.id) {
            if inward != 0. || outward != 0. {
                return Err(parameter(
                    "supports",
                    "a selected aperture must keep a common stationary plane (inward and outward zero)",
                ));
            }
            continue;
        }
        check_thickness(inward, outward, tolerance)?;
        // The common support solver shifts along the underlying chart's
        // normal. A reversed face has the opposite outward normal.
        let orientation = if face.orientation == Orientation::Forward {
            1.
        } else {
            -1.
        };
        if inward != 0. {
            inner_shifts.insert(face.id.clone(), -orientation * inward);
        }
        if outward != 0. {
            outer_shifts.insert(face.id.clone(), orientation * outward);
        }
    }

    let graph = Graph::build(body, tolerance)?;
    certify(body, &graph, tolerance)?;
    let move_hull = |shifts: &BTreeMap<FaceId, f64>| -> R<BrepBodyV2> {
        if shifts.is_empty() {
            return Ok(body.clone());
        }
        let edited = displaced_supports(
            body,
            &graph,
            shifts,
            &BTreeSet::new(),
            Vec3::zero(),
            tolerance,
            OP,
        )?;
        certify(&edited.body, &graph, tolerance)?;
        Ok(edited.body)
    };
    Ok((move_hull(&outer_shifts)?, move_hull(&inner_shifts)?))
}

#[cfg(test)]
#[path = "shell_variable_offset_tests.rs"]
mod tests;

#[cfg(test)]
mod resource_budget_tests {
    use super::*;
    use crate::brep::v2::{primitives::create_box, RigidPlacement};
    use tomo_geom::Plane;

    #[test]
    fn wave_b_support_budget_counts_before_edit_graph() {
        let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
        let b = create_box(BodyId("budget".into()), placement, 6., 4., 2.).unwrap();
        check_source_budget(&b).unwrap();
        // Topology counts of ordinary n-sided prisms: two caps + n walls.
        let prism_counts = |n| [1, n + 2, n + 2, 3 * n, 6 * n, 2 * n];
        assert!(within_source_budget(prism_counts(MAX_SUPPORT_PLANES - 2)));
        assert!(!within_source_budget(prism_counts(MAX_SUPPORT_PLANES - 1)));
    }
}
