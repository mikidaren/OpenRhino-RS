//! Read-only proof of cross-discipline positive material intersection.
//! Conservative exact support bounds are only broad phase. The narrow phase
//! uses certified rectangular solid supports or native B-Rep Intersection.
//! No display mesh, arbitrary geometric overlap tolerance, or guessed
//! result enters this report. Missing certificates remain explicit.
use crate::profession_container::Profession;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::{
        classify::CertifiedSolid,
        ops::{boolean_op, BooleanOpV2},
    },
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    measure::measure_with_tolerance,
    scene_bvh::{SceneAabb, SceneBvh},
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentOwnerV2},
    spatial_bounds::body_bounds,
    validate::validate,
    BodyId, BrepBodyV2, Orientation, RigidPlacement, ShellKind, Surface3D,
};

/// Namespaced physical identity. Definition bodies appear only under an
/// actual instance path, never as a second fictitious world-space solid.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalKey {
    pub profession: Profession,
    pub project_id: String,
    pub entity_id: String,
    pub instance_path: Vec<String>,
    pub object_id: Option<String>,
}

#[derive(Debug)]
pub struct PhysicalSolid<'a> {
    pub key: PhysicalKey,
    pub body: Cow<'a, BrepBodyV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryIssue {
    pub profession: Profession,
    pub project_id: String,
    pub root_id: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct PhysicalInventory<'a> {
    pub solids: Vec<PhysicalSolid<'a>>,
    pub issues: Vec<InventoryIssue>,
    /// Curves, points and open sheets are not positive material volumes.
    pub non_solid_count: usize,
}

fn closed_solid(body: &BrepBodyV2) -> bool {
    body.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && body.shells.iter().all(|s| s.kind != ShellKind::Open)
}

/// Borrow loose native geometry and materialize only occurrence placements in
/// isolated copies. The native leaf walker certifies its binary64 composition;
/// non-rigid/reflected or unrepresentable occurrence charts stay unverified.
pub fn physical_inventory<'a>(
    profession: Profession,
    project_id: &str,
    session: &'a KernelSessionV2,
) -> PhysicalInventory<'a> {
    let issue = |root_id: String, reason: String| InventoryIssue {
        profession,
        project_id: project_id.into(),
        root_id,
        reason,
    };
    let mut out = PhysicalInventory::default();
    let graph = session.document_graph();
    let mut root_objects = BTreeMap::new();
    if let Some(graph) = graph {
        for obj in &graph.objects {
            if let DocumentGeometryV2::SessionEntity { id } = &obj.geometry {
                if matches!(obj.owner, DocumentOwnerV2::Model) {
                    root_objects.insert(id, &obj.id.0);
                }
            }
        }
    }
    for (id, entity) in session.entities() {
        let Some(body) = entity.body().filter(|b| closed_solid(b)) else {
            out.non_solid_count += 1;
            continue;
        };
        out.solids.push(PhysicalSolid {
            key: PhysicalKey {
                profession,
                project_id: project_id.into(),
                entity_id: id.0.clone(),
                instance_path: vec![],
                object_id: root_objects.get(id).map(|s| (*s).clone()),
            },
            body: Cow::Borrowed(body),
        });
    }
    let Some(graph) = graph else {
        return out;
    };
    let objects = graph
        .objects
        .iter()
        .map(|o| (&o.id, o))
        .collect::<BTreeMap<_, _>>();
    let roots = graph
        .instances
        .iter()
        .filter(|row| matches!(row.owner, DocumentOwnerV2::Model))
        .map(|row| row.id.clone())
        .collect::<Vec<_>>();
    // Batch shares the graph index. If one unsupported occurrence spoils a
    // whole native batch, isolate each root so the supported rest is covered.
    let leaves = match session.resolve_document_occurrence_leaves_batch(&roots, 32_768) {
        Ok(leaves) => leaves,
        Err(_) => {
            let mut leaves = vec![];
            for root in &roots {
                match session.resolve_document_occurrence_leaves(root, 4096) {
                    Ok(rows) if leaves.len() + rows.len() <= 32_768 => leaves.extend(rows),
                    Ok(_) => out.issues.push(issue(
                        root.0.clone(),
                        "Native occurrence aggregate proof budget exceeded".into(),
                    )),
                    Err(e) => out
                        .issues
                        .push(issue(root.0.clone(), format!("Native occurrence: {e}"))),
                }
            }
            leaves
        }
    };
    for leaf in leaves {
        let root = leaf.root_instance_id.0.clone();
        let Some(object) = objects.get(&leaf.object_id) else {
            out.issues
                .push(issue(root, "Native occurrence object unavailable".into()));
            continue;
        };
        let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else {
            out.issues.push(issue(
                root,
                "Native occurrence definition geometry unavailable".into(),
            ));
            continue;
        };
        let Some(body) = entity.body().filter(|b| closed_solid(b)) else {
            out.non_solid_count += 1;
            continue;
        };
        let matrix = leaf.geometry_to_world;
        let column = |i: usize| Vec3::new(matrix[0][i], matrix[1][i], matrix[2][i]);
        let placement = RigidPlacement::try_from(Plane {
            origin: column(3),
            x_axis: column(0),
            y_axis: column(1),
            normal: column(2),
        });
        let Some(placement) = placement
            .ok()
            .filter(|_| !leaf.orientation_reversed && matrix[3] == [0., 0., 0., 1.])
        else {
            out.issues.push(issue(
                root,
                "Native collision needs a representable rigid occurrence chart".into(),
            ));
            continue;
        };
        let mut body = body.clone();
        body.placement = placement;
        out.solids.push(PhysicalSolid {
            key: PhysicalKey {
                profession,
                project_id: project_id.into(),
                entity_id: leaf.entity_id.0,
                instance_path: leaf.instance_path.into_iter().map(|id| id.0).collect(),
                object_id: Some(leaf.object_id.0),
            },
            body: Cow::Owned(body),
        });
    }
    out.solids.sort_by(|a, b| a.key.cmp(&b.key));
    out.issues
        .sort_by(|a, b| (&a.root_id, &a.reason).cmp(&(&b.root_id, &b.reason)));
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PairProof {
    Disjoint {
        witness: String,
    },
    Contact {
        dimension: usize,
        witness: String,
    },
    HardClash {
        witness: String,
        intersection_volume_m3: Option<f64>,
    },
    Unverified {
        reason: String,
    },
}

fn known_bounds(body: &BrepBodyV2) -> Option<SceneAabb> {
    let b = body_bounds(body)?;
    SceneAabb::new(b.min, b.max).ok()
}

/// One exact pair, on immutable input B-Reps. Independent projects may have
/// reused the same BodyId: rename only a detached operand's owner ID to avoid
/// native Boolean's same-document identity rejection. Topology is unchanged.
pub fn prove_pair(a: &BrepBodyV2, b: &BrepBodyV2, tolerance: f64) -> PairProof {
    if !tolerance.is_finite() || tolerance <= 0. {
        return PairProof::Unverified {
            reason: "Expected positive finite geometry tolerance".into(),
        };
    }
    if !closed_solid(a) || !closed_solid(b) {
        return PairProof::Unverified {
            reason: "Pair includes non-solid native geometry".into(),
        };
    }
    if let (Some(a), Some(b)) = (body_bounds(a), body_bounds(b)) {
        if !a.intersects(&b) {
            return PairProof::Disjoint {
                witness: "conservative_native_support_bounds".into(),
            };
        }
    }
    let rectangular = match (
        rectangular_support(a, tolerance).and_then(|r| r.world(a.placement.frame())),
        rectangular_support(b, tolerance).and_then(|r| r.world(b.placement.frame())),
    ) {
        (Some(ra), Some(rb)) => rectangular_pair(ra, rb),
        _ => None,
    };
    // An independently certified material gap or boundary-only contact can
    // avoid a native volumetric operation that has no material to return.
    if let Some(proof @ (PairProof::Disjoint { .. } | PairProof::Contact { .. })) = &rectangular {
        return proof.clone();
    }
    let native = native_intersection(a, b, tolerance);
    match (native, rectangular) {
        // If native and independent exact support certificates disagree, do
        // not silently select either as a geometric authority.
        (PairProof::Disjoint { .. }, Some(PairProof::HardClash { .. })) => PairProof::Unverified {
            reason: "Native intersection and certified rectangular material overlap disagree"
                .into(),
        },
        (PairProof::Unverified { .. }, Some(rect @ PairProof::HardClash { .. })) => rect,
        // Preserve the independent exact scalar if the returned native
        // solid is certified but its rounded SI measurement is unavailable.
        (
            PairProof::HardClash {
                witness,
                intersection_volume_m3: None,
            },
            Some(PairProof::HardClash {
                intersection_volume_m3: Some(volume),
                ..
            }),
        ) => PairProof::HardClash {
            witness,
            intersection_volume_m3: Some(volume),
        },
        (proof, _) => proof,
    }
}

fn native_material<'a>(bodies: impl Iterator<Item = &'a BrepBodyV2>, tolerance: f64) -> PairProof {
    let mut count = 0usize;
    let mut volume = Some(0.0_f64);
    for body in bodies {
        if !closed_solid(body) || validate(body, tolerance).is_err() {
            return PairProof::Unverified {
                reason: "Native intersection did not return certified closed solids".into(),
            };
        }
        count += 1;
        volume = volume.and_then(|sum| {
            let value = measure_with_tolerance(body, tolerance).ok()?.volume;
            let total = sum + value;
            (value > 0. && total.is_finite()).then_some(total)
        });
    }
    if count == 0 {
        return PairProof::Disjoint {
            witness: "native_brep_intersection_empty".into(),
        };
    }
    // Native Boolean and validator certify positive material; an unavailable
    // rounded SI scalar is not replaced with a guessed number.
    PairProof::HardClash {
        witness: "native_brep_intersection_solid".into(),
        intersection_volume_m3: volume,
    }
}

fn detached_session_intersection(a: &BrepBodyV2, b: &BrepBodyV2) -> Result<PairProof, String> {
    // Use the actual native transaction used by the desktop for independently
    // placed bodies (certified chart rebase and planar general fallbacks).
    // Both operands are isolated clones; no live project edits or IDs mutate.
    let mut session = KernelSessionV2::new("discipline-clash-proof").map_err(|e| e.to_string())?;
    session
        .import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
        .map_err(|e| e.to_string())?;
    let reply = session
        .execute_at(
            1,
            KernelCommandV2::Boolean {
                left: a.id.clone(),
                right: b.id.clone(),
                operation: BooleanOpV2::Intersection,
            },
        )
        .map_err(|e| e.to_string())?;
    let KernelOutputV2::Edited { change } = reply.output else {
        return Err("Detached native intersection did not return its committed edit".into());
    };
    if reply.base_revision != 1 || reply.revision != 2 || session.revision() != 2 {
        return Err("Detached native intersection did not publish a result".into());
    }
    // The native Boolean editor's change receipt upserts every output,
    // including a geometrically unchanged surviving operand, and removes
    // consumed input IDs. The fresh detached session must contain exactly
    // the receipt's output set (possibly empty), not stale input geometry.
    let inputs = BTreeSet::from([EntityIdV2::from(&a.id), EntityIdV2::from(&b.id)]);
    let ids: BTreeSet<_> = change.upserted.iter().cloned().collect();
    let removed: BTreeSet<_> = change.removed.iter().cloned().collect();
    let expected_removed: BTreeSet<_> = inputs.difference(&ids).cloned().collect();
    let current: BTreeSet<_> = session.entities().map(|(id, _)| id.clone()).collect();
    if ids.len() != change.upserted.len()
        || removed.len() != change.removed.len()
        || ids != current
        || removed != expected_removed
    {
        return Err("Detached native intersection result IDs differ from committed receipt".into());
    }
    let bodies = ids
        .iter()
        .map(|id| session.body(id).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(native_material(bodies.into_iter(), 1e-9))
}

fn native_intersection(a: &BrepBodyV2, b: &BrepBodyV2, tolerance: f64) -> PairProof {
    let right = if a.id == b.id {
        let mut copy = b.clone();
        let id = if a.id.0 == "discipline:detached-right" {
            "discipline:detached-alternate"
        } else {
            "discipline:detached-right"
        };
        copy.id = BodyId(id.into());
        Cow::Owned(copy)
    } else {
        Cow::Borrowed(b)
    };
    match boolean_op(a, &right, BooleanOpV2::Intersection, tolerance) {
        Ok(result) => native_material(result.bodies.iter(), tolerance),
        Err(e) => {
            // The native transaction owns its documented 1e-9 tolerance.
            // Do not silently substitute it for an explicit different caller
            // tolerance. Pack8 public merge preview uses that native default.
            if tolerance == 1e-9 {
                match detached_session_intersection(a,&right) {
                    Ok(proof)=>return proof,
                    Err(other)=>return PairProof::Unverified { reason:format!("Native B-Rep intersection not certified: {e}; placed native transaction: {other}") },
                }
            }
            PairProof::Unverified {
                reason: format!("Native B-Rep intersection not certified: {e}"),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialPair {
    pub first: PhysicalKey,
    pub second: PhysicalKey,
    pub proof: PairProof,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialPreview {
    pub pairs: Vec<SpatialPair>,
    pub checked: usize,
    pub broad_phase_pruned: usize,
    pub inventory_issues: Vec<InventoryIssue>,
    pub non_solid_count: usize,
}
impl SpatialPreview {
    pub fn complete(&self) -> bool {
        self.inventory_issues.is_empty()
            && self
                .pairs
                .iter()
                .all(|pair| !matches!(pair.proof, PairProof::Unverified { .. }))
    }
}

/// Cross-compare any changed physical occurrences against the full selected
/// four-profession overlay. Only material geometry changes need be supplied in
/// changed keys. Removed solids need no clash test; geometry affected by a
/// changed instance/definition is a concrete changed world occurrence.
pub fn preview_spatial(
    inventories: &[PhysicalInventory<'_>],
    changed: &BTreeSet<PhysicalKey>,
    tolerance: f64,
) -> Result<SpatialPreview, String> {
    let mut out = SpatialPreview::default();
    let mut map = BTreeMap::new();
    for inventory in inventories {
        out.inventory_issues
            .extend(inventory.issues.iter().cloned());
        out.non_solid_count += inventory.non_solid_count;
        for solid in &inventory.solids {
            if map.insert(&solid.key, solid).is_some() {
                return Err("Duplicate physical solid identity in selected overlay".into());
            }
        }
    }
    out.inventory_issues.sort_by(|a, b| {
        (a.profession, &a.project_id, &a.root_id, &a.reason).cmp(&(
            b.profession,
            &b.project_id,
            &b.root_id,
            &b.reason,
        ))
    });
    let index = SceneBvh::build(
        map.iter()
            .map(|(&key, solid)| (key, known_bounds(&solid.body))),
    )
    .map_err(|err| err.to_string())?;
    let mut checked = BTreeSet::new();
    let counts = map
        .keys()
        .fold(BTreeMap::<Profession, usize>::new(), |mut counts, key| {
            *counts.entry(key.profession).or_default() += 1;
            counts
        });
    for key in changed {
        let Some(solid) = map.get(key) else {
            continue;
        };
        let candidates = if let Some(bounds) = known_bounds(&solid.body) {
            index.query_overlap(bounds).candidates
        } else {
            index.all_candidates().candidates
        };
        let count = candidates
            .iter()
            .filter(|other| other.profession != key.profession)
            .count();
        // Directed broad-phase pruning count (changed keys may share pairs).
        out.broad_phase_pruned += map.len() - counts[&key.profession] - count;
        for other in candidates {
            if other.profession == key.profession {
                continue;
            }
            let pair = if key < other {
                (&solid.key, other)
            } else {
                (other, &solid.key)
            };
            if checked.insert(pair) {
                out.checked += 1;
                let proof = prove_pair(&map[pair.0].body, &map[pair.1].body, tolerance);
                if !matches!(proof, PairProof::Disjoint { .. }) {
                    out.pairs.push(SpatialPair {
                        first: pair.0.clone(),
                        second: pair.1.clone(),
                        proof,
                    });
                }
            }
        }
    }
    out.pairs
        .sort_by(|a, b| (&a.first, &a.second).cmp(&(&b.first, &b.second)));
    Ok(out)
}

// Exact rectangular support fallback shared in spirit with CLI lint_v2:
// enclosed 6-support solid, outward-rounded translation and interval proof.
// This is not a generic bbox collision predicate.
#[derive(Clone, Copy)]
struct Bounds {
    lo: f64,
    hi: f64,
}

fn sum_enclosure(a: f64, b: f64) -> Option<Bounds> {
    let sum = a + b;
    let from_b = sum - a;
    // TwoSum: exact result is sum + residual; widen only in that direction.
    let residual = (a - (sum - from_b)) + (b - from_b);
    if !sum.is_finite() || !residual.is_finite() {
        return None;
    }
    let bounds = match residual.partial_cmp(&0.)? {
        std::cmp::Ordering::Less => Bounds {
            lo: sum.next_down(),
            hi: sum,
        },
        std::cmp::Ordering::Equal => Bounds { lo: sum, hi: sum },
        std::cmp::Ordering::Greater => Bounds {
            lo: sum,
            hi: sum.next_up(),
        },
    };
    (bounds.lo.is_finite() && bounds.hi.is_finite()).then_some(bounds)
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn cardinal(v: Vec3) -> Option<(usize, f64)> {
    let entries = xyz(v);
    let i = entries.iter().position(|v| *v != 0.)?;
    (entries[i].abs() == 1. && entries.iter().enumerate().all(|(j, &v)| j == i || v == 0.))
        .then_some((i, entries[i]))
}

#[derive(Clone, Copy)]
struct RectSupport {
    lo: [f64; 3],
    hi: [f64; 3],
}

impl RectSupport {
    fn minimum_width(self) -> Option<Bounds> {
        let mut w = Bounds {
            lo: f64::INFINITY,
            hi: f64::INFINITY,
        };
        for k in 0..3 {
            let span = sum_enclosure(self.hi[k], -self.lo[k])?;
            if span.lo <= 0. {
                return None;
            }
            w.lo = w.lo.min(span.lo);
            w.hi = w.hi.min(span.hi);
        }
        Some(w)
    }

    fn world(self, p: Plane) -> Option<[(Bounds, Bounds); 3]> {
        let zero = Bounds { lo: 0., hi: 0. };
        let mut axes = [(zero, zero); 3];
        let mut mapped = [false; 3];
        let origin = xyz(p.origin);
        for (i, basis) in [p.x_axis, p.y_axis, p.normal].into_iter().enumerate() {
            let (k, s) = cardinal(basis)?;
            if std::mem::replace(&mut mapped[k], true) {
                return None;
            }
            let (a, z) = if s > 0. {
                (self.lo[i], self.hi[i])
            } else {
                (-self.hi[i], -self.lo[i])
            };
            axes[k] = (sum_enclosure(origin[k], a)?, sum_enclosure(origin[k], z)?);
        }
        Some(axes)
    }
}

/// Prove the entire material domain from its six supports and the kernel's
/// convex closure certificate. This is not the span of a bounding box around
/// an arbitrary shape, nor a point sample through a wall with windows.
fn rectangular_support(b: &BrepBodyV2, t: f64) -> Option<RectSupport> {
    if !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || b.faces.len() != 6
        || b.faces
            .iter()
            .any(|f| f.outer_loop.is_none() || !f.inner_loops.is_empty())
    {
        return None;
    }
    let proof = CertifiedSolid::from_body(b, t).ok()?;
    let mut lo = [None; 3];
    let mut hi = [None; 3];
    for f in &b.faces {
        let Surface3D::Plane { mut frame } = f.surface else {
            return None;
        };
        if f.orientation == Orientation::Reversed {
            frame.normal = -frame.normal;
        }
        let (axis, side) = cardinal(frame.normal)?;
        if !proof.matches_outward_planar_support(&f.id, frame).ok()? {
            return None;
        }
        let target = if side > 0. { &mut hi } else { &mut lo };
        if target[axis].replace(xyz(frame.origin)[axis]).is_some() {
            return None;
        }
    }
    let [Some(x0), Some(y0), Some(z0)] = lo else {
        return None;
    };
    let [Some(x1), Some(y1), Some(z1)] = hi else {
        return None;
    };
    let rect = RectSupport {
        lo: [x0, y0, z0],
        hi: [x1, y1, z1],
    };
    rect.minimum_width()?;
    Some(rect)
}

/// For two positive finite binary64 operands, the exact product's integer
/// significand is at most 106 bits. After removing trailing binary zeros,
/// <=53 significant bits and a finite normal rounded product certify that
/// the mathematical product is exactly representable (no hidden rounding or
/// subnormal underflow). Otherwise keep the overlap scalar unavailable.
fn exact_positive_mul(a: f64, b: f64) -> Option<f64> {
    if !(a.is_finite() && a > 0. && b.is_finite() && b > 0.) {
        return None;
    }
    let mantissa = |v: f64| {
        let bits = v.to_bits();
        let frac = bits & ((1u64 << 52) - 1);
        if bits >> 52 & 0x7ff == 0 {
            frac as u128
        } else {
            (frac | (1u64 << 52)) as u128
        }
    };
    let m = mantissa(a) * mantissa(b);
    let value = a * b;
    let bits = 128 - m.leading_zeros() - m.trailing_zeros();
    (bits <= 53 && value.is_normal()).then_some(value)
}

fn rectangular_pair(a: [(Bounds, Bounds); 3], b: [(Bounds, Bounds); 3]) -> Option<PairProof> {
    let mut dimension = 0;
    let mut unresolved = false;
    let mut volume = Some(1.0_f64);
    for ((a0, a1), (b0, b1)) in a.into_iter().zip(b) {
        if a1.hi < b0.lo || b1.hi < a0.lo {
            return Some(PairProof::Disjoint {
                witness: "certified_rectangular_support_intervals".into(),
            });
        }
        if a1.lo.min(b1.lo) > a0.hi.max(b0.hi) {
            dimension += 1;
            volume = volume.and_then(|prior| {
                // Endpoint bounds may be outward-rounded. Report a scalar
                // only if the selected intersection endpoints themselves
                // and their positive subtraction are certified exact.
                let endpoints = [a0, a1, b0, b1];
                if endpoints.iter().any(|p| p.lo != p.hi) {
                    return None;
                }
                let span = sum_enclosure(a1.lo.min(b1.lo), -a0.lo.max(b0.lo))?;
                if span.lo != span.hi || span.lo <= 0. {
                    return None;
                }
                exact_positive_mul(prior, span.lo)
            });
            continue;
        }
        let exact_same = |x: Bounds, y: Bounds| x.lo == x.hi && x.lo == y.lo && y.lo == y.hi;
        if !(exact_same(a1, b0) || exact_same(b1, a0)) {
            unresolved = true;
        }
    }
    match (unresolved, dimension) {
        (true, _) => None,
        (false, 3) => Some(PairProof::HardClash {
            witness: "certified_rectangular_support_intervals".into(),
            intersection_volume_m3: volume,
        }),
        (false, _) => Some(PairProof::Contact {
            dimension,
            witness: "certified_rectangular_support_intervals".into(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{
        primitives::{create_box, create_sphere},
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };
    const TOL: f64 = 1e-9;
    fn placed(at: Vec3) -> RigidPlacement {
        RigidPlacement::try_from(Plane {
            origin: at,
            ..Plane::xy()
        })
        .unwrap()
    }
    fn brick(id: &str, x: f64) -> BrepBodyV2 {
        create_box(BodyId(id.into()), placed(Vec3::new(x, 0., 0.)), 1., 1., 1.).unwrap()
    }
    #[test]
    fn native_bricks_contact_overlap_coincidence_and_gap() {
        let a = brick("shared-id", 0.);
        for (x, expected) in [(0., 3), (0.5, 3), (1., 2), (1.5, 0)] {
            let b = brick("shared-id", x);
            let pair = prove_pair(&a, &b, TOL);
            match expected {
                3 => assert!(matches!(pair, PairProof::HardClash { .. }), "{pair:?}"),
                2 => assert!(
                    matches!(pair, PairProof::Contact { dimension: 2, .. }),
                    "{pair:?}"
                ),
                _ => assert!(matches!(pair, PairProof::Disjoint { .. }), "{pair:?}"),
            }
        }
    }
    fn prism(id: &str, xy: &[[f64; 2]], z0: f64, z1: f64) -> BrepBodyV2 {
        create_extrude_profile(
            BodyId(id.into()),
            &PlanarProfile {
                frame: Plane {
                    origin: Vec3::new(0., 0., z0),
                    ..Plane::xy()
                },
                outer: xy
                    .iter()
                    .zip(xy.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., z1 - z0),
            TOL,
        )
        .unwrap()
    }
    #[test]
    fn native_boolean_containment_and_same_owner_ids() {
        // The native kernel's existing independent golden Boolean witness:
        // [0,0,0]..[6,5,4] contains [1,1,1]..[3,2,3] (4 m³).
        // Test the native narrow phase separately from the fast rectangular certificate.
        let outer = prism("same", &[[0., 0.], [6., 0.], [6., 5.], [0., 5.]], 0., 4.);
        let inner = prism("same", &[[1., 1.], [3., 1.], [3., 2.], [1., 2.]], 1., 3.);
        let same = (outer.clone(), inner.clone());
        let result = prove_pair(&outer, &inner, TOL);
        assert!(
            matches!(&result,PairProof::HardClash{witness,intersection_volume_m3:Some(v)} if witness=="native_brep_intersection_solid" && (*v-4.).abs()<1e-8),
            "{result:?}"
        );
        assert_eq!(same, (outer.clone(), inner.clone()));
        let mut left = KernelSessionV2::new("contained-office").unwrap();
        let mut right = KernelSessionV2::new("contained-construction").unwrap();
        left.import_bodies_atomic_at(0, vec![outer]).unwrap();
        right.import_bodies_atomic_at(0, vec![inner]).unwrap();
        let inventory = [
            physical_inventory(Profession::Architecture, "office", &left),
            physical_inventory(Profession::Construction, "construction", &right),
        ];
        let report = preview_spatial(
            &inventory,
            &BTreeSet::from([inventory[1].solids[0].key.clone()]),
            TOL,
        )
        .unwrap();
        assert_eq!(report.pairs.len(), 1);
        assert_eq!(report.pairs[0].proof, result);
    }
    #[test]
    fn placed_native_triangle_clash_via_public_preview() {
        let triangle = prism("triangle", &[[1., 1.], [3., 1.], [1., 2.]], 1., 3.);
        let mut a = KernelSessionV2::new("office").unwrap();
        let mut c = KernelSessionV2::new("triangle").unwrap();
        a.execute_at(
            0,
            KernelCommandV2::BoxMm {
                id: BodyId("office".into()),
                origin_mm: [0, 0, 0],
                size_mm: [5000, 6000, 4000],
            },
        )
        .unwrap();
        c.import_bodies_atomic_at(0, vec![triangle]).unwrap();
        let before = (
            a.export_checkpoint_json().unwrap(),
            c.export_checkpoint_json().unwrap(),
        );
        let inventories = [
            physical_inventory(Profession::Architecture, "office", &a),
            physical_inventory(Profession::Construction, "construction", &c),
        ];
        let report = preview_spatial(
            &inventories,
            &BTreeSet::from([inventories[1].solids[0].key.clone()]),
            TOL,
        )
        .unwrap();
        assert!(report.complete());
        assert_eq!(report.pairs.len(), 1);
        assert!(
            matches!(&report.pairs[0].proof,PairProof::HardClash{witness,intersection_volume_m3:Some(v)} if witness=="native_brep_intersection_solid" && (*v-2.).abs()<1e-9),
            "{report:?}"
        );
        assert_eq!(
            before,
            (
                a.export_checkpoint_json().unwrap(),
                c.export_checkpoint_json().unwrap()
            )
        );
    }

    #[test]
    fn exact_rectangle_fallback_scalar_never_guesses_rounded_product() {
        fn endpoints(lo: [f64; 3], hi: [f64; 3]) -> [(Bounds, Bounds); 3] {
            std::array::from_fn(|i| {
                (
                    Bounds {
                        lo: lo[i],
                        hi: lo[i],
                    },
                    Bounds {
                        lo: hi[i],
                        hi: hi[i],
                    },
                )
            })
        }
        let a = endpoints([0., 0., 0.], [5., 6., 4.]);
        let b = endpoints([4., 1., 1.], [6., 3., 3.]);
        assert!(
            matches!(rectangular_pair(a,b),Some(PairProof::HardClash{intersection_volume_m3:Some(v),..})if v==4.)
        );
        assert_eq!(exact_positive_mul(1.5, 2.), Some(3.));
        assert_eq!(exact_positive_mul(0.1, 0.1), None);
    }

    #[test]
    fn preview_checks_changed_body_against_all_other_professions() {
        let mut a = KernelSessionV2::new("architecture").unwrap();
        let mut c = KernelSessionV2::new("construction").unwrap();
        let mut p = KernelSessionV2::new("planning").unwrap();
        let mut l = KernelSessionV2::new("landscape").unwrap();
        a.import_bodies_atomic_at(0, vec![brick("same", 0.)])
            .unwrap();
        c.import_bodies_atomic_at(0, vec![brick("same", 0.5)])
            .unwrap();
        p.import_bodies_atomic_at(0, vec![brick("same", 1.5)])
            .unwrap();
        l.import_bodies_atomic_at(0, vec![brick("same", 20.)])
            .unwrap();
        let inventory = [
            physical_inventory(Profession::Architecture, "arch", &a),
            physical_inventory(Profession::Construction, "cons", &c),
            physical_inventory(Profession::Planning, "plan", &p),
            physical_inventory(Profession::Landscape, "land", &l),
        ];
        let changed = BTreeSet::from([inventory[1].solids[0].key.clone()]);
        let report = preview_spatial(&inventory, &changed, TOL).unwrap();
        assert!(report.complete());
        assert_eq!(report.pairs.len(), 2);
        assert!(report
            .pairs
            .iter()
            .any(|p| matches!(p.proof, PairProof::HardClash { .. })));
        assert!(report
            .pairs
            .iter()
            .any(|p| matches!(p.proof, PairProof::Contact { dimension: 2, .. })));
        assert!(report.broad_phase_pruned >= 1);
        assert_ne!(report.pairs[0].first, report.pairs[0].second);
    }
    #[test]
    fn actual_block_occurrences_not_definition_at_origin() {
        use std::sync::Arc;
        use tomo_nurbs::brep::v2::{
            command::KernelEntityV2,
            session_document::{
                DocumentDefinitionV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2,
                DocumentInstanceV2, DocumentLayerV2, DocumentMaterialSourceV2,
                DocumentObjectModeV2, DocumentObjectV2,
            },
        };
        let id = |i: u32| DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}"));
        let instance = |i, x| {
            let matrix = [
                [1., 0., 0., x],
                [0., 1., 0., 0.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: id(i),
                name: format!("instance-{i}"),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: id(2),
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: matrix,
                metre_transform: matrix,
            }
        };
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![DocumentLayerV2 {
                id: id(1),
                name: "model".into(),
                parent: None,
                material: None,
                color: [0; 4],
                plot_color: [0; 4],
                plot_weight_mm: 0.,
                visible: true,
                locked: false,
                expanded: true,
            }],
            materials: vec![],
            groups: vec![],
            definitions: vec![DocumentDefinitionV2 {
                id: id(2),
                name: "shared".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 0,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![id(3)],
            }],
            objects: vec![DocumentObjectV2 {
                id: id(3),
                name: "stock".into(),
                owner: DocumentOwnerV2::Definition { id: id(2) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: Arc::new(KernelEntityV2::Body {
                        body: brick("stock", 0.),
                    }),
                },
            }],
            instances: vec![instance(4, 10.), instance(5, 20.)],
        };
        let mut architecture = KernelSessionV2::new("arch-block").unwrap();
        architecture
            .import_document_atomic_at(0, graph, vec![])
            .unwrap();
        let before = architecture.export_checkpoint_json().unwrap();
        let mut construction = KernelSessionV2::new("construction-block").unwrap();
        construction
            .import_bodies_atomic_at(0, vec![brick("stock", 10.5)])
            .unwrap();
        let inventory = [
            physical_inventory(Profession::Architecture, "arch", &architecture),
            physical_inventory(Profession::Construction, "cons", &construction),
        ];
        assert_eq!(inventory[0].solids.len(), 2);
        assert!(inventory[0].issues.is_empty());
        assert_ne!(
            inventory[0].solids[0].key.instance_path,
            inventory[0].solids[1].key.instance_path
        );
        let report = preview_spatial(
            &inventory,
            &BTreeSet::from([inventory[1].solids[0].key.clone()]),
            TOL,
        )
        .unwrap();
        assert!(report.complete());
        assert_eq!(report.pairs.len(), 1);
        assert_eq!(report.pairs[0].first.instance_path, vec![id(4).0]);
        assert!(matches!(report.pairs[0].proof, PairProof::HardClash { .. }));
        assert_eq!(architecture.export_checkpoint_json().unwrap(), before);
    }

    #[test]
    fn unsupported_pair_is_explicit_not_a_bbox_clash() {
        let a = brick("brick", 0.);
        let b = create_sphere(BodyId("sphere".into()), placed(Vec3::zero()), 1.).unwrap();
        let proof = prove_pair(&a, &b, TOL);
        assert!(
            matches!(
                proof,
                PairProof::HardClash { .. } | PairProof::Unverified { .. }
            ),
            "{proof:?}"
        );
    }
}
