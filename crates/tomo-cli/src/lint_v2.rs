//! Deterministic read-only diagnostics for exact TOMO B-Reps. Display
//! buffers never enter these checks. A missing proof is not a bad model.

use crate::exact_io::{flat_render_checkpoint, ExactIntakeError};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::{
    placement::PlacementError,
    v2::{
        boolean::{
            classify::CertifiedSolid,
            ops::{boolean_op, BooleanOpV2},
        },
        command::KernelEntityV2,
        measure::measure_with_tolerance,
        validate::validate,
        BrepBodyV2, BrepV2Error, Curve3D, Orientation, PCurve2D, Shell, ShellKind, Surface3D,
    },
};

const MAX_BODIES: usize = 65_536;
const MAX_FACES: usize = 256;
const MAX_BODY_TOPOLOGY: usize = 65_536;
// The explicit clearance pair retains its narrower geometric proof limit.
const MAX_TOPOLOGY: usize = 8192;
// Large flat scenes have independent small shells. Bound aggregate scanned
// topology and spline payload separately from nonlinear exact pair proofs.
const MAX_TOTAL_TOPOLOGY: usize = 4 * 1024 * 1024;
const MAX_SPLINE_ITEMS: usize = 131_072;
const MAX_PAIRS: usize = 64;
pub(crate) const MAX_EXPLICIT_PAIRS: usize = 128;
// Expanding the lightweight enumeration never expands the expensive exact
// Boolean proof budget; each attempted Boolean also retains its topology cap.
const MAX_BOOLEAN_PAIR_ATTEMPTS: usize = 64;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LintOptions {
    pub tolerance_m: f64,
    pub min_wall_m: Option<f64>,
    pub require_closed: bool,
    pub check_intersections: bool,
    pub pair_budget: Option<usize>,
}

impl Default for LintOptions {
    fn default() -> Self {
        Self {
            tolerance_m: 1e-9,
            min_wall_m: None,
            require_closed: false,
            check_intersections: false,
            pair_budget: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Verified,
    Unverified,
    Invalid,
}

impl Status {
    fn code(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Unverified => "unverified",
            Self::Invalid => "invalid",
        }
    }
}

fn options_ok(o: LintOptions) -> bool {
    let positive = |x: f64| x.is_finite() && x > 0.;
    positive(o.tolerance_m)
        && o.min_wall_m.is_none_or(positive)
        && o.pair_budget
            .is_none_or(|n| o.check_intersections && (1..=MAX_EXPLICIT_PAIRS).contains(&n))
}

fn issue(code: &str, reason: &str) -> Value {
    json!({"code": code, "reason": reason})
}

fn proof_error(e: &BrepV2Error) -> (Status, Value) {
    use BrepV2Error::*;
    let (status, code) = match e {
        DuplicateId(_) => (Status::Invalid, "duplicate_topology_id"),
        MissingReference(_) => (Status::Invalid, "missing_topology_reference"),
        InvalidTopology { .. } => (Status::Invalid, "invalid_topology"),
        InvalidGeometry { .. } => (Status::Invalid, "invalid_geometry"),
        InvalidParameter { .. } => (Status::Invalid, "invalid_parameter"),
        UnsupportedGeometry { .. } => (Status::Unverified, "unsupported_geometry"),
        UnsupportedDegeneracy { .. } => (Status::Unverified, "uncertified_degeneracy"),
        UnsupportedInterchange(_) => (Status::Unverified, "unsupported_exchange"),
        Placement(PlacementError::PrecisionLoss) => (Status::Unverified, "world_precision"),
        Placement(_) => (Status::Invalid, "invalid_placement"),
        Nurbs(_) => (Status::Invalid, "invalid_spline"),
        Serialization(_) => (Status::Invalid, "invalid_serialization"),
    };
    let mut diagnostic = issue(code, &e.to_string());
    match e {
        DuplicateId(id)
        | MissingReference(id)
        | InvalidTopology { entity: id, .. }
        | InvalidGeometry { entity: id, .. } => diagnostic["entity"] = json!(id),
        _ => {}
    }
    (status, diagnostic)
}

fn report(
    options: LintOptions,
    status: Status,
    bodies: Vec<Value>,
    intersections: Vec<Value>,
    diagnostics: Vec<Value>,
) -> Value {
    let mut value = json!({
        "schema": "tomo.brep-lint/1",
        "command": "lint",
        "ok": status == Status::Verified,
        "status": status.code(),
        "tolerance_m": options.tolerance_m,
        "minimum_wall_m": options.min_wall_m,
        "require_closed": options.require_closed,
        "check_intersections": options.check_intersections,
        "bodies": bodies,
        "intersections": intersections,
        "diagnostics": diagnostics
    });
    // Legacy/default receipts remain unchanged; the explicit enumeration
    // reports the requested scope, including every unresolved pair.
    if let Some(budget) = options.pair_budget {
        let n = value["bodies"].as_array().map_or(0, Vec::len);
        let pairs = value["intersections"].as_array().expect("array receipt");
        let count = |kind: &str| pairs.iter().filter(|p| p["classification"] == kind).count();
        let attempted_boolean = pairs
            .iter()
            .filter(|p| {
                matches!(
                    p["proof"].as_str(),
                    Some(
                        "exact_boolean_separation"
                            | "positive_exact_boolean_solid"
                            | "exact_boolean_cannot_certify_pair"
                    )
                )
            })
            .count();
        value["pair_scope"] = json!({
            "requested_pair_budget":budget,"hard_pair_cap":MAX_EXPLICIT_PAIRS,
            "max_exact_boolean_attempts":MAX_BOOLEAN_PAIR_ATTEMPTS,
            "exact_boolean_attempts":attempted_boolean,
            "total_pairs":if n==0 {None} else {Some(n.saturating_mul(n.saturating_sub(1))/2)},
            "enumerated_pairs":pairs.len(),"not_enumerated_pairs":if n==0 {None} else {Some((n.saturating_mul(n.saturating_sub(1))/2).saturating_sub(pairs.len()))},"disjoint":count("disjoint"),
            "contact":count("contact"),"intersecting":count("intersecting"),
            "unverified":count("unverified"),
            "complete_enumeration":n>0 && pairs.len()==n.saturating_mul(n.saturating_sub(1))/2,
            "all_pairs_certified":n>0 && pairs.len()==n.saturating_mul(n.saturating_sub(1))/2 && count("unverified")==0
        });
    }
    value
}

pub(crate) fn lint_input_error(e: &BrepV2Error, options: LintOptions) -> Value {
    let (status, diagnostic) = proof_error(e);
    report(options, status, vec![], vec![], vec![diagnostic])
}

fn topology_rows(b: &BrepBodyV2) -> usize {
    [
        b.vertices.len(),
        b.edges.len(),
        b.coedges.len(),
        b.loops.len(),
        b.faces.len(),
        b.shells.len(),
    ]
    .into_iter()
    .chain(b.shells.iter().map(|s| s.faces.len()))
    .chain(b.faces.iter().map(|f| f.inner_loops.len()))
    .chain(b.loops.iter().map(|l| l.coedges.len()))
    .fold(0, usize::saturating_add)
}

fn spline_items(b: &BrepBodyV2) -> usize {
    let points = |curve: &Curve3D| match curve {
        Curve3D::NurbsCurve { curve } => {
            curve.control_points.len().saturating_add(curve.knots.len())
        }
        _ => 0,
    };
    b.edges
        .iter()
        .map(|e| points(&e.curve))
        .chain(b.faces.iter().map(|f| {
            match &f.surface {
                Surface3D::ExtrudedSurface { profile, .. }
                | Surface3D::RevolvedSurface { profile, .. } => points(profile),
                Surface3D::NurbsSurface { surface } => surface
                    .control_points
                    .len()
                    .saturating_add(surface.knots_u.len())
                    .saturating_add(surface.knots_v.len()),
                _ => 0,
            }
        }))
        .chain(b.coedges.iter().map(|c| match &c.pcurve {
            PCurve2D::NurbsCurve {
                knots,
                control_points,
                ..
            } => knots.len().saturating_add(control_points.len()),
            _ => 0,
        }))
        .fold(0, usize::saturating_add)
}

fn shell_report(b: &BrepBodyV2, shell: &Shell) -> Value {
    // Call only after the exact validator established every reference and
    // the incidence graph; this summarizes it, rather than re-certifying it.
    let faces: BTreeMap<_, _> = b.faces.iter().map(|f| (&f.id, f)).collect();
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let mut face_ids = shell.faces.iter().collect::<Vec<_>>();
    face_ids.sort();
    let mut v = BTreeSet::new();
    let mut e = BTreeSet::new();
    let mut free = BTreeMap::new();
    let mut boundary = BTreeMap::<_, Vec<_>>::new();
    let mut ring_count = 0;
    let mut coedge_count = 0;
    let mut face_term = 0;
    for id in &face_ids {
        let f = faces[id];
        face_term += 1 - f.inner_loops.len() as i64;
        for ring_id in f.outer_loop.iter().chain(&f.inner_loops) {
            ring_count += 1;
            for cc in &loops[ring_id].coedges {
                coedge_count += 1;
                let c = coedges[cc];
                let edge = edges[&c.edge];
                v.insert(&edge.start);
                v.insert(&edge.end);
                e.insert(&edge.id);
                if c.twin.is_none() {
                    free.insert(
                        &edge.id,
                        json!({"edge_id":edge.id,"face_id":id,"loop_id":ring_id,"coedge_id":cc}),
                    );
                    boundary.entry(&edge.start).or_default().push(&edge.end);
                    boundary.entry(&edge.end).or_default().push(&edge.start);
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut cycles = 0i64;
    for &vertex in boundary.keys() {
        if !seen.contains(vertex) {
            cycles += 1;
            let mut pending = vec![vertex];
            while let Some(x) = pending.pop() {
                if seen.insert(x) {
                    pending.extend(boundary[x].iter().copied());
                }
            }
        }
    }
    let chi = if ring_count == 0 && face_ids.len() == 1 {
        match faces[face_ids[0]].surface {
            Surface3D::Sphere { .. } => Some(2),
            Surface3D::Torus { .. } => Some(0),
            _ => None,
        }
    } else {
        Some(v.len() as i64 - e.len() as i64 + face_term)
    };
    json!({
        "shell_id": shell.id,
        "kind": shell.kind,
        "face_ids": face_ids,
        "vertex_count": v.len(),
        "edge_count": e.len(),
        "loop_count": ring_count,
        "coedge_count": coedge_count,
        "boundary_cycles": cycles,
        "euler_characteristic": chi,
        "genus": chi.map(|x| (2 - cycles - x) / 2),
        "free_edges": free.into_values().collect::<Vec<_>>()
    })
}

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

fn thickness(o: LintOptions, rect: Option<RectSupport>) -> (Status, Value) {
    let Some(required) = o.min_wall_m else {
        return (Status::Verified, json!({"status":"not_requested"}));
    };
    let Some(span) = rect.and_then(RectSupport::minimum_width) else {
        return (
            Status::Unverified,
            json!({"status":"unverified","code":"rectangular_support_required"}),
        );
    };
    let status = if span.lo >= required {
        Status::Verified
    } else if span.hi < required {
        Status::Invalid
    } else {
        Status::Unverified
    };
    (
        status,
        json!({
            "status":status.code(),"proof":"six_convex_rectangular_supports","frame":"body_local_si",
            "lower_m":span.lo,"upper_m":span.hi
        }),
    )
}

#[derive(Clone, Copy)]
enum Pair {
    Disjoint,
    Contact { dimension: usize },
    Intersecting,
    Unverified,
}

fn rectangular_pair(a: [(Bounds, Bounds); 3], b: [(Bounds, Bounds); 3]) -> Pair {
    let mut dimension = 0;
    let mut unresolved = false;
    for ((a0, a1), (b0, b1)) in a.into_iter().zip(b) {
        if a1.hi < b0.lo || b1.hi < a0.lo {
            return Pair::Disjoint;
        }
        if a1.lo.min(b1.lo) > a0.hi.max(b0.hi) {
            dimension += 1;
            continue;
        }
        let exact_same = |x: Bounds, y: Bounds| x.lo == x.hi && x.lo == y.lo && y.lo == y.hi;
        if !(exact_same(a1, b0) || exact_same(b1, a0)) {
            unresolved = true;
        }
    }
    match (unresolved, dimension) {
        (true, _) => Pair::Unverified,
        (false, 3) => Pair::Intersecting,
        (false, _) => Pair::Contact { dimension },
    }
}

fn cross(
    a: &BrepBodyV2,
    ar: Option<RectSupport>,
    b: &BrepBodyV2,
    br: Option<RectSupport>,
    t: f64,
    boolean_remaining: &mut usize,
) -> (Pair, &'static str) {
    if let (Some(a), Some(b)) = (
        ar.and_then(|p| p.world(a.placement.frame())),
        br.and_then(|p| p.world(b.placement.frame())),
    ) {
        return (
            rectangular_pair(a, b),
            "enclosed_rectangular_support_intervals",
        );
    }
    if a.placement != b.placement || topology_rows(a) + topology_rows(b) > 512 {
        return (Pair::Unverified, "no_common_bounded_exact_boolean");
    }
    if *boolean_remaining == 0 {
        return (Pair::Unverified, "exact_boolean_pair_budget");
    }
    *boolean_remaining -= 1;
    match boolean_op(a, b, BooleanOpV2::Intersection, t) {
        Ok(result) if result.bodies.is_empty() => (Pair::Disjoint, "exact_boolean_separation"),
        // The exact Boolean path and native validator already proved every
        // returned solid has positive material. The bounds never vote for overlap.
        Ok(result)
            if result.bodies.iter().all(|b| {
                b.shells.iter().any(|s| s.kind == ShellKind::Outer)
                    && b.shells.iter().all(|s| s.kind != ShellKind::Open)
            }) =>
        {
            (Pair::Intersecting, "positive_exact_boolean_solid")
        }
        _ => (Pair::Unverified, "exact_boolean_cannot_certify_pair"),
    }
}

fn world_measure(b: &BrepBodyV2, t: f64) -> Value {
    // Informational: rounded world measurements can be unavailable even
    // after full local topology/solid verification (e.g. survey datum).
    match measure_with_tolerance(b, t) {
        Ok(m) => json!({
            "status":"verified","area_m2":m.area,"volume_m3":m.volume,
            "centroid_m":xyz(m.centroid),"min_m":xyz(m.bounds.min),"max_m":xyz(m.bounds.max)
        }),
        Err(e) => {
            let (_, diagnostic) = proof_error(&e);
            json!({"status":"unverified","diagnostic":diagnostic})
        }
    }
}

pub(crate) fn within_report_topology_budget<'a>(
    bodies: impl IntoIterator<Item = &'a BrepBodyV2>,
) -> bool {
    let (mut rows, mut spline) = (0usize, 0usize);
    for body in bodies {
        rows = rows.saturating_add(topology_rows(body));
        spline = spline.saturating_add(spline_items(body));
        if rows > MAX_TOTAL_TOPOLOGY || spline > MAX_SPLINE_ITEMS {
            return false;
        }
    }
    true
}

pub(crate) fn lint_checkpoint(path: &Path, options: LintOptions) -> Result<Value, ExactIntakeError> {
    // Borrow from one native cold open. The generic small-tool intake clones
    // bodies and imposes a 64-body limit intended for other exact operations.
    let session = flat_render_checkpoint(path)?;
    let mut bodies = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err(ExactIntakeError::UnsupportedScene(
                "a body-only operation cannot silently omit standalone curves or points",
            ));
        };
        if bodies.len() == MAX_BODIES {
            return Err(ExactIntakeError::UnsupportedScene(
                "flat B-Rep lint supports at most 65,536 bodies",
            ));
        }
        bodies.push(body);
    }
    Ok(lint_bodies(&bodies, options))
}

pub(crate) fn lint_bodies(bodies: &[&BrepBodyV2], options: LintOptions) -> Value {
    if !options_ok(options) {
        return report(
            options,
            Status::Invalid,
            vec![],
            vec![],
            vec![issue(
                "invalid_options",
                "tolerance/minimum wall width must be positive and finite; explicit pair budget requires intersection checks and must be 1..=128",
            )],
        );
    }
    let global =
        |status, code, reason| report(options, status, vec![], vec![], vec![issue(code, reason)]);
    if bodies.is_empty() {
        return global(
            Status::Unverified,
            "no_brep_bodies",
            "the input has no exact B-Rep bodies",
        );
    }
    if bodies.len() > MAX_BODIES || !within_report_topology_budget(bodies.iter().copied()) {
        return global(
            Status::Unverified,
            "document_budget",
            "exact diagnostics exceed the document resource budget",
        );
    }

    let mut sorted = bodies.to_vec();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    if sorted.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return global(
            Status::Invalid,
            "duplicate_body_id",
            "body IDs must identify distinct models",
        );
    }
    let mut prepared = Vec::new();
    let mut rows = Vec::with_capacity(sorted.len());
    let mut status = Status::Verified;
    let mut diagnostics = Vec::new();
    let mut intersections = Vec::new();
    for b in sorted {
        let geometry = if b.faces.len() > MAX_FACES || topology_rows(b) > MAX_BODY_TOPOLOGY {
            Err((
                Status::Unverified,
                issue(
                    "body_budget",
                    "body exceeds the exact shell diagnostic budget",
                ),
            ))
        } else {
            validate(b, options.tolerance_m).map_err(|e| proof_error(&e))
        };
        let Err((state, diagnostic)) = geometry else {
            let mut shells = b.shells.iter().collect::<Vec<_>>();
            shells.sort_by(|a, b| a.id.cmp(&b.id));
            let closed = shells.iter().any(|s| s.kind == ShellKind::Outer)
                && shells.iter().all(|s| s.kind != ShellKind::Open);
            let pending_rect = (options.min_wall_m.is_some() || options.check_intersections)
                .then(|| rectangular_support(b, options.tolerance_m))
                .flatten();
            if options.check_intersections && (closed || options.pair_budget.is_some()) {
                prepared.push((b, pending_rect, closed));
            }
            let (width_state, width) = thickness(options, pending_rect);
            let (state, findings) = if options.require_closed && !closed {
                (
                    Status::Invalid,
                    vec![issue(
                        "not_closed",
                        "the validated open shell is not a watertight solid",
                    )],
                )
            } else {
                (width_state, vec![])
            };
            status = status.max(state);
            rows.push(json!({
                "body_id":b.id,"status":state.code(),"watertight":closed,
                "shells":shells.into_iter().map(|s| shell_report(b,s)).collect::<Vec<_>>(),
                "thickness":width,"measurement":world_measure(b, options.tolerance_m),
                "diagnostics":findings
            }));
            continue;
        };
        status = status.max(state);
        if options.pair_budget.is_some() {
            prepared.push((b, None, false));
        }
        let width = if options.min_wall_m.is_some() {
            "unverified"
        } else {
            "not_requested"
        };
        rows.push(
            json!({"body_id":b.id,"status":state.code(),"watertight":null,
            "shells":[],"thickness":{"status":width},"diagnostics":[diagnostic]}),
        );
    }
    if options.check_intersections {
        if (prepared.len() != bodies.len() || prepared.iter().any(|r| !r.2)) && bodies.len() > 1 {
            status = status.max(Status::Unverified);
            diagnostics.push(issue(
                "cross_excluded_body",
                "at least one body is open or has no valid solid proof",
            ));
        }
        let n = prepared.len();
        let pair_budget = options.pair_budget.unwrap_or(MAX_PAIRS);
        let mut boolean_remaining = MAX_BOOLEAN_PAIR_ATTEMPTS;
        if n.saturating_mul(n.saturating_sub(1)) / 2 > pair_budget {
            status = status.max(Status::Unverified);
            diagnostics.push(issue(
                "pair_budget",
                "exact intersection checks exceed the bounded pair count",
            ));
        } else {
            for i in 0..n {
                for j in i + 1..n {
                    let (a, ar, eligible_a) = prepared[i];
                    let (b, br, eligible_b) = prepared[j];
                    let (classification, proof) = if eligible_a && eligible_b {
                        cross(a, ar, b, br, options.tolerance_m, &mut boolean_remaining)
                    } else {
                        (Pair::Unverified, "excluded_unvalidated_or_open_body")
                    };
                    let (kind, dimension) = match classification {
                        Pair::Disjoint => ("disjoint", None),
                        Pair::Contact { dimension } => ("contact", Some(dimension)),
                        Pair::Intersecting => {
                            status = status.max(Status::Invalid);
                            ("intersecting", Some(3))
                        }
                        Pair::Unverified => {
                            status = status.max(Status::Unverified);
                            ("unverified", None)
                        }
                    };
                    intersections.push(json!({"a":a.id,"b":b.id,"classification":kind,"dimension":dimension,"proof":proof}));
                }
            }
        }
    }
    report(options, status, rows, intersections, diagnostics)
}

// A separate explicit-pair query, sharing the same material-domain proof
// and interval/contact classifier as lint; no generic AABB distance.
#[path = "clearance_v2.rs"]
mod clearance;
pub(crate) use clearance::clearance_pair;

#[cfg(test)]
#[path = "lint_v2_tests.rs"]
mod tests;
