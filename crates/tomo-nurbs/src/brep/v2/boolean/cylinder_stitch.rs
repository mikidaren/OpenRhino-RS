//! Exact circular-rim sewing for already-selected constant-V wall and disk
//! patches. Not a classifier, a fitted cylinder builder, or a Boolean
//! operand dispatcher. The planar bridge remains independent.
use super::super::*;
use super::stitch::{StitchFace, StitchLineage, StitchRail, StitchUse, StitchedShell};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, TAU};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean.cylinder_stitch";

fn refuse(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn precision(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

#[derive(Clone, Copy)]
struct Dyadic(i128, i32);
fn dyadic(x: f64) -> Option<Dyadic> {
    if x == 0. {
        return Some(Dyadic(0, 0));
    }
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0x7ff {
        return None;
    }
    let fraction = bits & ((1u64 << 52) - 1);
    let m = if exp == 0 {
        fraction
    } else {
        fraction | (1u64 << 52)
    };
    let zero = m.trailing_zeros();
    let m = i128::from(m >> zero);
    Some(Dyadic(
        if bits >> 63 == 0 { m } else { -m },
        (if exp == 0 { -1074 } else { exp - 1023 - 52 }) + zero as i32,
    ))
}
fn product(a: f64, b: f64) -> Option<Dyadic> {
    let Dyadic(am, ae) = dyadic(a)?;
    let Dyadic(bm, be) = dyadic(b)?;
    Some(Dyadic(am * bm, ae + be))
}
fn zero_sum(terms: &[Dyadic]) -> Option<bool> {
    let base = terms
        .iter()
        .filter(|t| t.0 != 0)
        .map(|t| t.1)
        .min()
        .unwrap_or(0);
    let mut sum = 0i128;
    for &Dyadic(m, e) in terms.iter().filter(|t| t.0 != 0) {
        let sh = u32::try_from(e - base).ok()?;
        if sh >= 127 {
            return None;
        }
        sum = sum.checked_add(m.checked_mul(1i128 << sh)?)?;
    }
    Some(sum == 0)
}
fn scalar_affine(origin: f64, terms: &[(f64, f64)], target: f64) -> Option<bool> {
    let Dyadic(m, e) = dyadic(target)?;
    let mut v = Vec::with_capacity(terms.len() + 2);
    v.push(dyadic(origin)?);
    v.push(Dyadic(-m, e));
    for &(a, b) in terms {
        v.push(product(a, b)?);
    }
    zero_sum(&v)
}
fn affine_eq(origin: Vec3, terms: &[(Vec3, f64)], target: Vec3) -> R<()> {
    let a = xyz(origin);
    let b = xyz(target);
    for j in 0..3 {
        let factors = terms
            .iter()
            .map(|&(v, t)| (xyz(v)[j], t))
            .collect::<Vec<_>>();
        match scalar_affine(a[j], &factors, b[j]) {
            Some(true) => {}
            Some(false) => {
                return Err(precision(
                    "source harmonic center, phase anchor or seam lift is not exact",
                ));
            }
            None => return Err(precision("source dyadic proof exceeded bounded arithmetic")),
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Zero,
    Quarter,
    Half,
    ThreeQuarter,
}
fn phase(u: f64) -> R<Phase> {
    // Cardinal phases in the existing binary64 angle convention. Prove
    // equality to an integer multiple of the exact authored FRAC_PI_2
    // value, not to a rounded sin/cos sample, no tolerance/modulo snap.
    for k in -8i32..=8 {
        if scalar_affine(0., &[(FRAC_PI_2, f64::from(k))], u) == Some(true) {
            return Ok(match k.rem_euclid(4) {
                0 => Phase::Zero,
                1 => Phase::Quarter,
                2 => Phase::Half,
                _ => Phase::ThreeQuarter,
            });
        }
    }
    Err(refuse(
        "only exact cardinal unwrapped rim phases are certified",
    ))
}
fn full_span(range: ParameterRange) -> R<Phase> {
    if !range.min.is_finite()
        || !range.max.is_finite()
        || range.max <= range.min
        || scalar_affine(range.min, &[(TAU, 1.)], range.max) != Some(true)
    {
        return Err(refuse("expected an exact whole-turn source interval"));
    }
    let a = phase(range.min)?;
    if phase(range.max)? != a {
        return Err(refuse(
            "full-turn endpoint does not retain the native phase",
        ));
    }
    Ok(a)
}
fn at_phase(f: Plane, p: Phase) -> (Vec3, Vec3) {
    match p {
        Phase::Zero => (f.x_axis, f.y_axis),
        Phase::Quarter => (f.y_axis, -f.x_axis),
        Phase::Half => (-f.x_axis, -f.y_axis),
        Phase::ThreeQuarter => (-f.y_axis, f.x_axis),
    }
}
fn range(r: ParameterRange) -> bool {
    r.min.is_finite() && r.max.is_finite() && r.max > r.min
}
fn opposite(a: Orientation, b: Orientation) -> bool {
    a != b
}
fn reversed(o: Orientation) -> bool {
    o == Orientation::Reversed
}
fn sign(o: Orientation) -> f64 {
    if reversed(o) { -1. } else { 1. }
}

fn check_key(k: &str) -> R<()> {
    if k.is_empty() || k.len() > 256 {
        Err(refuse("invalid bounded cylinder identity key"))
    } else {
        Ok(())
    }
}
fn circle_use(
    u: &StitchUse,
    wall: Plane,
    radius: f64,
    v: f64,
    native_phase: Phase,
) -> R<(Vec3, Vec3, Vec3)> {
    let rail = &u.rail;
    let Curve3D::Circle { frame, radius: rr } = rail.curve else {
        return Err(refuse(
            "constant-V section does not own an analytic circle master",
        ));
    };
    if !radius.is_finite()
        || radius <= 0.
        || rr != radius
        || rail.start.key != rail.end.key
        || rail.start.position != rail.end.position
    {
        return Err(refuse(
            "circle radius or periodic anchor topology disagrees",
        ));
    }
    let authored = full_span(rail.domain)?;
    let (ax, ay) = at_phase(frame, authored);
    let (native_x, native_y) = at_phase(wall, native_phase);
    if ax != native_x || ay != native_y || frame.normal != wall.normal {
        return Err(refuse(
            "circle master changes the native angular phase or wall axis",
        ));
    }
    affine_eq(wall.origin, &[(wall.normal, v)], frame.origin)?;
    affine_eq(frame.origin, &[(ax, radius)], rail.start.position)?;
    Ok((frame.origin, ax, ay))
}

fn seam_use(u: &StitchUse, wall: Plane, radius: f64, start_v: f64, end_v: f64, ph: Phase) -> R<()> {
    let rail = &u.rail;
    let Curve3D::Line { start, end } = rail.curve else {
        return Err(refuse("wall seam needs its authored straight master"));
    };
    if !range(rail.domain)
        || rail.start.key == rail.end.key
        || rail.start.position == rail.end.position
        || rail.domain.min < 0.
        || rail.domain.max > 1.
    {
        return Err(refuse("invalid restricted authored seam interval"));
    }
    for (p, t) in [
        (rail.start.position, rail.domain.min),
        (rail.end.position, rail.domain.max),
    ] {
        // Evaluate the original master exactly. Never recompute a snapped seam.
        affine_eq(start, &[(end, t), (start, -t)], p)?;
    }
    let (a, z) = if reversed(u.orientation) {
        (rail.end.position, rail.start.position)
    } else {
        (rail.start.position, rail.end.position)
    };
    let (x, _) = at_phase(wall, ph);
    // For the admitted canonical four-use rectangle the high-U use traverses
    // increasing V and the low-U copy decreasing V, on one increasing master.
    affine_eq(wall.origin, &[(x, radius), (wall.normal, start_v)], a)?;
    affine_eq(wall.origin, &[(x, radius), (wall.normal, end_v)], z)
}

fn same_rail(a: &StitchRail, b: &StitchRail) -> bool {
    a.key == b.key
        && a.start.key == b.start.key
        && a.end.key == b.end.key
        && a.start.position == b.start.position
        && a.end.position == b.end.position
        && a.curve == b.curve
        && a.domain == b.domain
}

fn disk_use(
    disk: &StitchFace,
    wall: Plane,
    radius: f64,
    v: f64,
    ph: Phase,
    wall_use: &StitchUse,
    upper: bool,
) -> R<()> {
    let Surface3D::Plane { frame } = disk.surface else {
        return Err(refuse("rim neighbour must be a selected planar disk"));
    };
    let [cap] = disk.boundary.as_slice() else {
        return Err(refuse("selected cap does not have a single circular trim"));
    };
    if !opposite(wall_use.orientation, cap.orientation) || !same_rail(&wall_use.rail, &cap.rail) {
        return Err(refuse(
            "wall and cap do not have opposite uses of one exact authoritative rim",
        ));
    }
    if frame.normal * sign(disk.orientation) != wall.normal * (if upper { 1. } else { -1. }) {
        return Err(refuse(
            "selected disk outward normal does not match the actual V side",
        ));
    }
    let PCurve2D::Arc {
        center,
        radius: rr,
        angles,
        reversed: reverse,
    } = cap.pcurve
    else {
        return Err(refuse(
            "selected cap lacks its actual authored circular UV trim",
        ));
    };
    if rr != radius
        || reverse != reversed(disk.orientation)
        || !range(disk.domain.u)
        || !range(disk.domain.v)
    {
        return Err(refuse(
            "selected disk radius, direction or chart domain disagrees",
        ));
    }
    for (d, c) in [(disk.domain.u, center[0]), (disk.domain.v, center[1])] {
        // Domain inequalities use exact dyadic differences where in doubt.
        for (a, b, s) in [(c, -radius, d.min), (d.max, -radius, c)] {
            let dx = (a + b) - s;
            if !dx.is_finite()
                || dx < 0.
                || (dx == 0. && scalar_affine(a, &[(b, 1.)], s) != Some(true))
            {
                return Err(refuse(
                    "disk domain does not cover its authoritative circular trim",
                ));
            }
        }
    }
    let p = full_span(angles)?;
    let (center_3d, x, y) = circle_use(cap, wall, radius, v, ph)?;
    let (cx, cy) = at_phase(frame, p);
    affine_eq(
        frame.origin,
        &[(frame.x_axis, center[0]), (frame.y_axis, center[1])],
        center_3d,
    )?;
    // Equal phase direction and equal signed harmonic coefficients prove the
    // entire lifted trim, including the orientation-reversing cap chart case.
    if cx != x || cy * sign(disk.orientation) != y * sign(cap.orientation) {
        return Err(refuse(
            "disk UV arc changes the native circle phase or direction",
        ));
    }
    Ok(())
}

fn certify<'a>(f: &'a StitchFace, caps: &[StitchFace; 2]) -> R<()> {
    let Surface3D::Cylinder { frame, radius } = f.surface else {
        return Err(refuse("sewing profile requires one right-cylinder wall"));
    };
    if f.orientation != Orientation::Forward || !range(f.domain.v) || f.boundary.len() != 4 {
        return Err(refuse(
            "wall does not carry its complete outward rectangular trim",
        ));
    }
    let p = full_span(f.domain.u)?;
    let (u0, u1) = (f.domain.u.min, f.domain.u.max);
    let (v0, v1) = (f.domain.v.min, f.domain.v.max);
    let uv = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let mut sides: [Option<&StitchUse>; 4] = [None; 4];
    for w in &f.boundary {
        let PCurve2D::Line { start, end, domain } = w.pcurve else {
            return Err(refuse(
                "wall does not retain exact directed affine chart sides",
            ));
        };
        if !range(domain) {
            return Err(refuse(
                "wall pcurve parameter range is not finite and increasing",
            ));
        }
        let i = (0..4)
            .find(|&j| start == uv[j] && end == uv[(j + 1) % 4])
            .ok_or_else(|| refuse("wall UV trim does not traverse a complete native rectangle"))?;
        if sides[i].replace(w).is_some() {
            return Err(refuse("wall duplicates one UV side"));
        }
    }
    let first = f
        .boundary
        .iter()
        .position(|w| std::ptr::eq(w, sides[0].unwrap()))
        .unwrap();
    if !(0..4).all(|j| std::ptr::eq(&f.boundary[(first + j) % 4], sides[j].unwrap())) {
        return Err(refuse("wall rectangle has wrong directed side order"));
    }
    let [Some(lower), Some(s1), Some(upper), Some(s0)] = sides else {
        unreachable!("four unique sides");
    };
    if lower.orientation != Orientation::Forward
        || upper.orientation != Orientation::Reversed
        || !opposite(s1.orientation, s0.orientation)
        || !same_rail(&s0.rail, &s1.rail)
        || lower.rail.key == upper.rail.key
        || s0.rail.key == lower.rail.key
        || s0.rail.key == upper.rail.key
    {
        return Err(refuse(
            "wall does not own two distinct opposed rims and one true seam twin",
        ));
    }
    let (sl, su) = if reversed(s1.orientation) {
        (&s1.rail.end.key, &s1.rail.start.key)
    } else {
        (&s1.rail.start.key, &s1.rail.end.key)
    };
    if &lower.rail.start.key != sl || &upper.rail.start.key != su {
        return Err(refuse(
            "seam ends do not share the actual lower and upper rim anchors",
        ));
    }
    circle_use(lower, frame, radius, v0, p)?;
    circle_use(upper, frame, radius, v1, p)?;
    seam_use(s1, frame, radius, v0, v1, p)?;
    seam_use(s0, frame, radius, v1, v0, p)?;
    let matches = |d: &StitchFace, w: &StitchUse| {
        d.boundary.first().is_some_and(|c| c.rail.key == w.rail.key)
    };
    let (cap_l, cap_u) = if matches(&caps[0], lower) && matches(&caps[1], upper) {
        (&caps[0], &caps[1])
    } else if matches(&caps[1], lower) && matches(&caps[0], upper) {
        (&caps[1], &caps[0])
    } else {
        return Err(refuse(
            "both selected true disk caps must own their exact respective rims",
        ));
    };
    disk_use(cap_l, frame, radius, v0, p, lower, false)?;
    disk_use(cap_u, frame, radius, v1, p, upper, true)?;
    Ok(())
}

fn sort_sources(v: &mut Vec<TopologyRef>, src: &[TopologyRef]) -> R<()> {
    if src.len() > 64
        || src
            .iter()
            .any(|r| r.body.0.is_empty() || r.body.0.len() > 256)
    {
        return Err(refuse("invalid bounded body-qualified cylinder provenance"));
    }
    v.extend(src.iter().cloned());
    v.sort_by(|a, b| a.body.cmp(&b.body).then(a.entity.cmp(&b.entity)));
    v.dedup();
    if v.len() > 64 {
        return Err(refuse("cylinder provenance exceeds bounded owner count"));
    }
    Ok(())
}
fn add_lineage(
    out: &mut Vec<StitchLineage>,
    body: &BodyId,
    id: TopologyId,
    src: &[TopologyRef],
) -> R<()> {
    let mut sources = Vec::new();
    sort_sources(&mut sources, src)?;
    out.push(StitchLineage {
        output: TopologyRef {
            body: body.clone(),
            entity: id,
        },
        sources,
    });
    Ok(())
}

struct RailRecord {
    rail: StitchRail,
    uses: Vec<usize>,
    sources: Vec<TopologyRef>,
}

fn retain_loop_id(face: &StitchFace) -> LoopId {
    if let [
        TopologyRef {
            entity: TopologyId::Loop(id),
            ..
        },
    ] = face.loop_sources.as_slice()
    {
        return id.clone();
    }
    LoopId(format!("cylinder-loop:{}", face.key))
}
fn retain_coedge_id(face: &StitchFace, u: &StitchUse) -> CoedgeId {
    if let [
        TopologyRef {
            entity: TopologyId::Coedge(id),
            ..
        },
    ] = u.sources.as_slice()
    {
        return id.clone();
    }
    CoedgeId(format!(
        "cylinder-use:{}:{}:{}:{:?}",
        face.key.len(),
        face.key,
        u.rail.key,
        u.orientation
    ))
}

/// Assemble exactly one selected constant-V closed cylinder fragment. This
/// consumes original authored wall/seam and selected cap incidence; it
/// never calls a cylinder constructor or selects a Boolean material side.
/// Face/edge/vertex keys become actual output ID strings. Explicit unique
/// original loop/coedge provenance is likewise retained when supplied.
pub fn sew_selected_constant_v_cylinder(
    output: BodyId,
    placement: RigidPlacement,
    wall: &StitchFace,
    caps: &[StitchFace; 2],
    tolerance: f64,
) -> R<StitchedShell> {
    if !tolerance.is_finite() || tolerance <= 0. || tolerance > 1e-8 {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected positive finite tolerance at most 1e-8 m".into(),
        });
    }
    check_key(&output.0)?;
    certify(wall, caps)?;
    let mut ordered = [wall, &caps[0], &caps[1]];
    ordered.sort_by(|a, b| a.key.cmp(&b.key));
    let mut face_ids = BTreeSet::new();
    let mut loop_ids = BTreeSet::new();
    let mut coedge_ids = BTreeSet::new();
    let mut rails = BTreeMap::<String, RailRecord>::new();
    let mut vertices = BTreeMap::<String, (Vec3, Vec<TopologyRef>)>::new();
    let mut coords = BTreeMap::<[u64; 3], String>::new();
    let mut coedges = Vec::new();
    let mut loops = Vec::new();
    let mut faces = Vec::new();
    let mut lineage = Vec::new();
    for f in ordered {
        check_key(&f.key)?;
        let fid = FaceId(f.key.clone());
        let lid = retain_loop_id(f);
        check_key(&lid.0)?;
        if !face_ids.insert(fid.clone()) || !loop_ids.insert(lid.clone()) {
            return Err(refuse(
                "distinct selected cylinder owners cannot alias face or loop IDs",
            ));
        }
        let mut ring = Vec::new();
        // Cyclic order is geometric. Canonical rotate only to make the
        // output independent of the caller's loop start index.
        let index = f
            .boundary
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.rail
                    .key
                    .cmp(&b.rail.key)
                    .then(reversed(a.orientation).cmp(&reversed(b.orientation)))
            })
            .unwrap()
            .0;
        for i in 0..f.boundary.len() {
            let u = &f.boundary[(i + index) % f.boundary.len()];
            let r = &u.rail;
            check_key(&r.key)?;
            for v in [&r.start, &r.end] {
                check_key(&v.key)?;
                let bits = xyz(v.position).map(|x| if x == 0. { 0 } else { x.to_bits() });
                if !xyz(v.position).into_iter().all(f64::is_finite) {
                    return Err(refuse("nonfinite source cylinder vertex"));
                }
                if let Some(id) = coords.get(&bits) {
                    if id != &v.key {
                        return Err(refuse("coincident cylinder anchor keys cannot be welded"));
                    }
                } else {
                    coords.insert(bits, v.key.clone());
                }
                let stored = vertices
                    .entry(v.key.clone())
                    .or_insert_with(|| (v.position, Vec::new()));
                if stored.0 != v.position {
                    return Err(refuse(
                        "same cylinder anchor key has unequal exact positions",
                    ));
                }
                sort_sources(&mut stored.1, &v.sources)?;
            }
            let item = rails.entry(r.key.clone()).or_insert_with(|| RailRecord {
                rail: r.clone(),
                uses: Vec::new(),
                sources: Vec::new(),
            });
            if !same_rail(&item.rail, r) || item.uses.len() >= 2 {
                return Err(refuse(
                    "shared cylinder rail changes master or has more than two owners",
                ));
            }
            sort_sources(&mut item.sources, &r.sources)?;
            let cid = retain_coedge_id(f, u);
            if !coedge_ids.insert(cid.clone()) {
                return Err(refuse(
                    "distinct selected cylinder coedge uses cannot alias their IDs",
                ));
            }
            item.uses.push(coedges.len());
            coedges.push(Coedge {
                id: cid.clone(),
                edge: EdgeId(r.key.clone()),
                twin: None,
                orientation: u.orientation,
                pcurve: u.pcurve.clone(),
            });
            ring.push(cid.clone());
            add_lineage(&mut lineage, &output, TopologyId::Coedge(cid), &u.sources)?;
        }
        loops.push(Loop {
            id: lid.clone(),
            coedges: ring,
        });
        add_lineage(
            &mut lineage,
            &output,
            TopologyId::Loop(lid.clone()),
            &f.loop_sources,
        )?;
        faces.push(Face {
            id: fid.clone(),
            surface: f.surface.clone(),
            domain: f.domain,
            orientation: f.orientation,
            outer_loop: Some(lid),
            inner_loops: Vec::new(),
        });
        add_lineage(&mut lineage, &output, TopologyId::Face(fid), &f.sources)?;
    }
    if rails.len() != 3 || vertices.len() != 2 {
        return Err(refuse(
            "closed selected cylinder must have two anchors and three genuine owned rails",
        ));
    }
    let mut edge_records = Vec::new();
    for (key, r) in rails {
        let [a, b] = r.uses.as_slice() else {
            return Err(refuse("cylinder rail is open"));
        };
        if !opposite(coedges[*a].orientation, coedges[*b].orientation) {
            return Err(refuse("cylinder shared rail does not have opposed twins"));
        }
        coedges[*a].twin = Some(coedges[*b].id.clone());
        coedges[*b].twin = Some(coedges[*a].id.clone());
        let id = EdgeId(key);
        add_lineage(
            &mut lineage,
            &output,
            TopologyId::Edge(id.clone()),
            &r.sources,
        )?;
        edge_records.push(Edge {
            id,
            start: VertexId(r.rail.start.key),
            end: VertexId(r.rail.end.key),
            curve: r.rail.curve,
            domain: r.rail.domain,
        });
    }
    let mut vertex_records = Vec::new();
    for (id, (p, sources)) in vertices {
        let id = VertexId(id);
        vertex_records.push(Vertex {
            id: id.clone(),
            position: p,
        });
        add_lineage(&mut lineage, &output, TopologyId::Vertex(id), &sources)?;
    }
    let shell = Shell {
        id: ShellId("cylinder-shell".into()),
        kind: ShellKind::Outer,
        faces: faces.iter().map(|f| f.id.clone()).collect(),
    };
    add_lineage(
        &mut lineage,
        &output,
        TopologyId::Shell(shell.id.clone()),
        &[],
    )?;
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: output,
        placement,
        shells: vec![shell],
        faces,
        loops,
        coedges,
        edges: edge_records,
        vertices: vertex_records,
    };
    validate::validate(&body, tolerance)?;
    lineage.sort_by(|a, b| a.output.entity.cmp(&b.output.entity));
    Ok(StitchedShell { body, lineage })
}

#[cfg(test)]
#[path = "cylinder_stitch_tests.rs"]
mod tests;

use super::classify::CertifiedSolid;
use super::cylinder_trim::{CylinderTrimUse, CylinderWallSplit, WallSlot, split_cylinder_wall};
use super::ssi_analytic::{SupportIntersection, intersect_supports};
use super::stitch::StitchVertex;
use super::trim_split::{RailKey, TrimVertex, VertexOrigin};

fn qualified(id: &BodyId, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: id.clone(),
        entity,
    }
}
fn rail_sources(rail: &RailKey) -> Vec<TopologyRef> {
    match rail {
        RailKey::Authored(r) => vec![r.clone()],
        RailKey::Section(k) => vec![k.first.clone(), k.second.clone()],
    }
}
fn bridge_vertex(u: &TrimVertex, source: &BodyId, new_key: &str) -> R<StitchVertex> {
    let (key, sources) = match &u.origin {
        VertexOrigin::Authored(r) => {
            let TopologyId::Vertex(id) = &r.entity else {
                return Err(refuse("authored seam endpoint lacks vertex provenance"));
            };
            if &r.body != source {
                return Err(refuse(
                    "authored cylinder vertex belongs to a different source",
                ));
            }
            (id.0.clone(), vec![r.clone()])
        }
        VertexOrigin::OnRail { rail, .. } => (new_key.to_owned(), rail_sources(rail)),
    };
    Ok(StitchVertex {
        key,
        position: u.point,
        sources,
    })
}
fn bridge_wall_use(
    u: &CylinderTrimUse,
    source: &BodyId,
    rim_key: &str,
    vertex_key: &str,
) -> R<StitchUse> {
    let v = [
        bridge_vertex(&u.start, source, vertex_key)?,
        bridge_vertex(&u.end, source, vertex_key)?,
    ];
    let direction = u.interval.orientation();
    let [start, end] = if reversed(direction) {
        let [z, a] = v;
        [a, z]
    } else {
        v
    };
    let key = match &u.rail {
        RailKey::Authored(r) => {
            let TopologyId::Edge(id) = &r.entity else {
                return Err(refuse("authored cylindrical rail lacks edge provenance"));
            };
            if &r.body != source {
                return Err(refuse(
                    "authored cylindrical rail belongs to a different source",
                ));
            }
            id.0.clone()
        }
        RailKey::Section(_) => rim_key.to_owned(),
    };
    Ok(StitchUse {
        rail: StitchRail {
            key,
            start,
            end,
            curve: u.master.clone(),
            domain: u.interval.increasing(),
            sources: rail_sources(&u.rail),
        },
        orientation: direction,
        pcurve: u.pcurve.clone(),
        sources: u.authored_use.iter().cloned().collect(),
    })
}

fn retained_cap(
    body: &BrepBodyV2,
    id: &FaceId,
    wall_use: &CylinderTrimUse,
    rail: &StitchRail,
) -> R<StitchFace> {
    let face = body
        .faces
        .iter()
        .find(|f| &f.id == id)
        .ok_or_else(|| refuse("retained cap is not an owned source face"))?;
    let lid = face
        .outer_loop
        .as_ref()
        .ok_or_else(|| refuse("retained cap has no owned loop"))?;
    let ring = body
        .loops
        .iter()
        .find(|r| &r.id == lid)
        .ok_or_else(|| refuse("retained cap loop is missing"))?;
    let [cid] = ring.coedges.as_slice() else {
        return Err(refuse("retained cap needs one actual rim use"));
    };
    let use_ = body
        .coedges
        .iter()
        .find(|c| &c.id == cid)
        .ok_or_else(|| refuse("retained cap coedge is missing"))?;
    if use_.edge.0 != rail.key
        || !face.inner_loops.is_empty()
        || wall_use.authored_twin != Some(qualified(&body.id, TopologyId::Coedge(use_.id.clone())))
        || use_
            .twin
            .as_ref()
            .map(|id| qualified(&body.id, TopologyId::Coedge(id.clone())))
            != wall_use.authored_use
    {
        return Err(refuse(
            "retained source cap is not the actual reciprocal wall rim owner",
        ));
    }
    Ok(StitchFace {
        key: face.id.0.clone(),
        surface: face.surface.clone(),
        domain: face.domain,
        orientation: face.orientation,
        boundary: vec![StitchUse {
            rail: rail.clone(),
            orientation: use_.orientation,
            pcurve: use_.pcurve.clone(),
            sources: vec![qualified(&body.id, TopologyId::Coedge(use_.id.clone()))],
        }],
        sources: vec![qualified(&body.id, TopologyId::Face(face.id.clone()))],
        loop_sources: vec![qualified(&body.id, TopologyId::Loop(lid.clone()))],
    })
}

/// Sew one side of an actual SSI cylinder wall split and its two owned disks.
/// Re-check the source, cutter, exact support and finite admission before using
/// the sealed receipt. The retained cap is byte-for-byte in its source chart;
/// the new cap uses the exact section-centered cylinder chart covering the
/// same circle as the actual, body-qualified cutter plane.
pub fn stitch_axis_cylinder_cut(
    source: &BrepBodyV2,
    cutter: &BrepBodyV2,
    split: &CylinderWallSplit,
    keep_lower: bool,
    cap_id: FaceId,
    tolerance: f64,
) -> R<StitchedShell> {
    if source.placement != cutter.placement
        || source.id == cutter.id
        || source.faces.iter().any(|f| f.id == cap_id)
    {
        return Err(refuse(
            "cylinder and cutter need distinct ownership, common placement and a fresh cap ID",
        ));
    }
    let wall = if keep_lower {
        &split.below
    } else {
        &split.above
    };
    let TopologyId::Face(wall_id) = &wall.owner().entity else {
        return Err(refuse("split wall does not retain a face owner"));
    };
    let TopologyId::Face(cutter_id) = &split.section.plane_owner().entity else {
        return Err(refuse("split plane does not retain a face owner"));
    };
    if wall.owner().body != source.id
        || split.section.plane_owner().body != cutter.id
        || wall.placement() != source.placement
    {
        return Err(refuse(
            "split wall or plane does not belong to the exact supplied source",
        ));
    }
    let source_solid = CertifiedSolid::from_body(source, tolerance)?;
    let cutter_solid = CertifiedSolid::for_finite_cylinder_cutter(cutter, tolerance)?;
    let admission = source_solid.certify_cylinder_cut_by_convex(
        wall_id,
        &cutter_solid,
        cutter_id,
        split.section.axial(),
    )?;
    let SupportIntersection::Transverse(branches) =
        intersect_supports(source, wall_id, cutter, cutter_id)?
    else {
        return Err(refuse(
            "supplied cutter does not intersect the actual cylinder transversely",
        ));
    };
    let branch = branches
        .get(split.section.key().branch as usize)
        .ok_or_else(|| refuse("no actual SSI branch at the selected index"))?;
    let expected = split_cylinder_wall(
        source,
        wall_id,
        branch,
        split.section.key().branch,
        tolerance,
    )?;
    if &expected != split || admission.cut_v() != split.section.axial() {
        return Err(refuse(
            "split receipt differs from actual source wall/cutter SSI",
        ));
    }

    let rim_key = format!("cylinder-cut-rim:{}", cap_id.0);
    let vertex_key = format!("cylinder-cut-anchor:{}", cap_id.0);
    if source.edges.iter().any(|e| e.id.0 == rim_key)
        || source.vertices.iter().any(|v| v.id.0 == vertex_key)
    {
        return Err(refuse("new cut topology aliases the original source"));
    }
    let boundary = wall
        .uses()
        .iter()
        .map(|u| bridge_wall_use(u, &source.id, &rim_key, &vertex_key))
        .collect::<R<Vec<_>>>()?;
    let old_slot = if keep_lower {
        WallSlot::LowerRim
    } else {
        WallSlot::UpperRim
    };
    let old_index = wall
        .uses()
        .iter()
        .position(|u| u.slot == old_slot)
        .ok_or_else(|| refuse("selected wall lost its finite original rim"))?;
    let cut_slot = if keep_lower {
        WallSlot::UpperRim
    } else {
        WallSlot::LowerRim
    };
    let cut_index = wall
        .uses()
        .iter()
        .position(|u| u.slot == cut_slot)
        .ok_or_else(|| refuse("selected wall lost its finite SSI rim"))?;
    let cap = retained_cap(
        source,
        &admission.caps()[usize::from(!keep_lower)],
        &wall.uses()[old_index],
        &boundary[old_index].rail,
    )?;
    let new_wall_use = &boundary[cut_index];
    let Curve3D::Circle { frame, radius } = new_wall_use.rail.curve else {
        return Err(refuse("finite cut did not retain the analytic circle"));
    };
    let uv = split.section.plane_map().exact_uv(frame.origin)?;
    let actual = split.section.plane_map().chart();
    affine_eq(
        actual.origin,
        &[(actual.x_axis, uv[0]), (actual.y_axis, uv[1])],
        frame.origin,
    )?;
    let extent = ParameterRange {
        min: -radius,
        max: radius,
    };
    let sense = if keep_lower {
        Orientation::Forward
    } else {
        Orientation::Reversed
    };
    let cut_cap = StitchFace {
        key: cap_id.0,
        surface: Surface3D::Plane { frame },
        domain: SurfaceDomain {
            u: extent,
            v: extent,
        },
        orientation: sense,
        boundary: vec![StitchUse {
            rail: new_wall_use.rail.clone(),
            orientation: sense,
            pcurve: PCurve2D::Arc {
                center: [0., 0.],
                radius,
                angles: split.section.u_range(),
                reversed: reversed(sense),
            },
            sources: vec![split.section.plane_owner().clone()],
        }],
        sources: vec![split.section.plane_owner().clone()],
        loop_sources: Vec::new(),
    };
    let wall = StitchFace {
        key: wall_id.0.clone(),
        surface: Surface3D::Cylinder {
            frame: wall.frame(),
            radius: wall.radius(),
        },
        orientation: wall.orientation(),
        domain: wall.domain(),
        boundary,
        sources: vec![wall.owner().clone()],
        loop_sources: vec![qualified(
            &source.id,
            TopologyId::Loop(wall.source_loop().clone()),
        )],
    };
    let mut output = sew_selected_constant_v_cylinder(
        source.id.clone(),
        source.placement,
        &wall,
        &[cap, cut_cap],
        tolerance,
    )?;
    let [shell] = source.shells.as_slice() else {
        return Err(refuse("source cylinder must have one outward shell"));
    };
    let old_id = std::mem::replace(&mut output.body.shells[0].id, shell.id.clone());
    let receipt = output
        .lineage
        .iter_mut()
        .find(|l| l.output.entity == TopologyId::Shell(old_id.clone()))
        .ok_or_else(|| refuse("output cylinder shell provenance missing"))?;
    let same = qualified(&source.id, TopologyId::Shell(shell.id.clone()));
    receipt.output = same.clone();
    receipt.sources = vec![same];
    validate::validate(&output.body, tolerance)?;
    Ok(output)
}
