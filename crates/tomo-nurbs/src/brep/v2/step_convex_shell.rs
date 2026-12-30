//! Bounded source-unit certificate for a GENERAL pair of nested convex
//! planar closed shells. It uses the real STEP shell ownership graph and
//! support equations, not any architectural shape, triangulation or AABB.
use super::sealed_box_void_plan::{RawBoxShell, SealedVoidPlan};
use super::*;
use std::cmp::Ordering;

fn roles(body: &BrepBodyV2) -> Option<(usize, usize)> {
    match body.shells.as_slice() {
        [a, b] if a.kind == ShellKind::Outer && b.kind == ShellKind::Void => Some((0, 1)),
        [a, b] if a.kind == ShellKind::Void && b.kind == ShellKind::Outer => Some((1, 0)),
        _ => None,
    }
}

pub(super) fn candidate(body: &BrepBodyV2) -> bool {
    roles(body).is_some_and(|(a, b)| {
        let sizes = (body.shells[a].faces.len(), body.shells[b].faces.len());
        // Existing bounded profiles have independent, stricter raw gates.
        !matches!(sizes, (6, 6) | (10, 6))
            || body
                .faces
                .iter()
                .any(|f| matches!(f.surface, Surface3D::Plane {frame} if noncardinal(frame.normal)))
    })
}

fn noncardinal(n: Vec3) -> bool {
    xyz(n).into_iter().filter(|&k| k != 0.).count() > 1
}
pub(super) fn has_oblique_support(d: &Data, shell: u64) -> R<bool> {
    let faces = d.args(shell, "CLOSED_SHELL", 2)?[1].refs()?;
    check(
        (4..=64).contains(&faces.len()),
        "convex shell face count exceeds budget",
    )?;
    for f in faces {
        let p = d.args(f, "ADVANCED_FACE", 4)?[2].id()?;
        let a = d.args(p, "PLANE", 2)?[1].id()?;
        let n = d.args(a, "AXIS2_PLACEMENT_3D", 4)?[2].id()?;
        if noncardinal(d.triple(n, "DIRECTION")?) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn certify_native(body: &BrepBodyV2) -> R<(usize, usize)> {
    let (a, b) = roles(body).ok_or_else(|| err("expected one material shell and one void"))?;
    check(
        candidate(body)
            && body
                .shells
                .iter()
                .all(|s| (4..=64).contains(&s.faces.len()))
            && body.vertices.len() <= 256
            && body.edges.len() <= 384
            && body.faces.iter().all(|f| {
                matches!(f.surface, Surface3D::Plane { .. })
                    && f.outer_loop.is_some()
                    && f.inner_loops.is_empty()
            })
            && body
                .coedges
                .iter()
                .all(|c| matches!(c.pcurve,PCurve2D::Line{domain,..} if domain==UNIT))
            && body
                .edges
                .iter()
                .all(|e| matches!(e.curve, Curve3D::Line { .. }) && e.domain == UNIT),
        "convex shell exchange requires bounded planar faces and owned LINE boundaries",
    )?;
    // Native multi-shell validation proves strict volume, signs and
    // containment, plus complete loop/coedge ownership on both components.
    crate::brep::v2::validate::strict_convex_components(body, 1e-9)?;
    Ok((a, b))
}

/// Normalize decimal *syntax* without floating-point arithmetic. A STEP REAL
/// that rounds onto a different, representable author's number is outside
/// this binary64 interchange profile, not evidence of an exact incidence.
fn decimal_key(s: &str) -> Option<(bool, String, i32)> {
    if s.len() > 128 {
        return None;
    }
    let (s, e) = match s.split_once(['E', 'e']) {
        Some((s, e)) => (s, e.parse::<i32>().ok()?),
        None => (s, 0),
    };
    let neg = s.starts_with('-');
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    let (a, b) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if a.is_empty() && b.is_empty() {
        return None;
    }
    if !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = [a, b].concat();
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Some((false, String::new(), 0));
    }
    let normalized = significant.trim_end_matches('0');
    let exp = e
        .checked_sub(i32::try_from(b.len()).ok()?)?
        .checked_add(i32::try_from(significant.len() - normalized.len()).ok()?)?;
    Some((neg, normalized.to_owned(), exp))
}
pub(super) fn model_real(v: &Val) -> R<f64> {
    let x = v.real()?;
    let raw = decimal_key(v.atom()?)
        .ok_or_else(|| err("convex STEP numeric precision exceeds the interchange budget"))?;
    check(
        Some(raw) == decimal_key(&real(x)),
        "convex STEP conversion would discard decimal precision",
    )?;
    Ok(x)
}
pub(super) fn model_triple(d: &Data, id: u64, kind: &str) -> R<Vec3> {
    let list = d.args(id, kind, 2)?[1].list()?;
    let [x, y, z] = list else {
        return Err(err("expected three coordinates"));
    };
    vec_ok(Vec3::new(model_real(x)?, model_real(y)?, model_real(z)?))
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn bounded(x: f64) -> bool {
    x == 0. || (1e-60..=1e60).contains(&x.abs())
}
fn vec_ok(p: Vec3) -> R<Vec3> {
    check(
        xyz(p).into_iter().all(bounded),
        "convex raw coordinate exceeds exact predicate budget",
    )?;
    Ok(p)
}
fn diff(a: Vec3, b: Vec3) -> R<Vec3> {
    let c = vec_ok(a - b)?;
    for ((a, b), s) in xyz(a).into_iter().zip(xyz(b)).zip(xyz(c)) {
        // TwoSum with second operand -b. A lost low bit is not discarded.
        let v = s - a;
        check(
            (a - (s - v)) + (-b - v) == 0.,
            "convex raw coordinate difference loses precision",
        )?;
    }
    Ok(c)
}
fn sum_exact(e: &mut Vec<f64>, mut x: f64) {
    let mut out = Vec::with_capacity(e.len() + 1);
    for &a in e.iter() {
        let s = x + a;
        let v = s - x;
        let tail = (x - (s - v)) + (a - v);
        if tail != 0. {
            out.push(tail);
        }
        x = s;
    }
    if x != 0. {
        out.push(x);
    }
    *e = out;
}
// Exact sign of the sum of at most three products on the admitted dyadic
// exponents. FMA supplies each product tail, TwoSum keeps the complete sum.
fn products(terms: &[(f64, f64)]) -> Ordering {
    let mut e = Vec::new();
    for &(a, b) in terms {
        let p = a * b;
        sum_exact(&mut e, a.mul_add(b, -p));
        sum_exact(&mut e, p);
    }
    e.last().map_or(Ordering::Equal, |&x| {
        if x < 0. {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    })
}
fn dot(a: Vec3, b: Vec3) -> Ordering {
    products(&[(a.x, b.x), (a.y, b.y), (a.z, b.z)])
}
fn parallel(a: Vec3, b: Vec3) -> bool {
    [
        (a.y, b.z, -a.z, b.y),
        (a.z, b.x, -a.x, b.z),
        (a.x, b.y, -a.y, b.x),
    ]
    .into_iter()
    .all(|(p, q, r, s)| products(&[(p, q), (r, s)]) == Ordering::Equal)
}
fn vertex(d: &Data, id: u64) -> R<Vec3> {
    model_triple(
        d,
        d.args(id, "VERTEX_POINT", 2)?[1].id()?,
        "CARTESIAN_POINT",
    )
}

fn owned_shell(d: &Data, shell: &RawBoxShell, others: &[Vec3]) -> R<()> {
    use Ordering::{Equal, Greater, Less};
    let vertices = shell
        .vertices
        .iter()
        .map(|&v| Ok((v, vertex(d, v)?)))
        .collect::<R<BTreeMap<_, _>>>()?;
    for &ei in shell.edges.keys() {
        let e = d.args(ei, "EDGE_CURVE", 5)?;
        let (p, q) = (vertices[&e[1].id()?], vertices[&e[2].id()?]);
        let line = d.args(e[3].id()?, "LINE", 3)?;
        let anchor = model_triple(d, line[1].id()?, "CARTESIAN_POINT")?;
        let v = d.args(line[2].id()?, "VECTOR", 3)?;
        let dir = model_triple(d, v[1].id()?, "DIRECTION")?;
        let mag = model_real(&v[2])?;
        let delta = diff(q, p)?;
        let sense = if e[4].sense()? == Orientation::Forward {
            Greater
        } else {
            Less
        };
        check(
            mag.is_finite()
                && mag > 0.
                && parallel(delta, dir)
                && parallel(diff(p, anchor)?, dir)
                && dot(delta, dir) == sense,
            "convex STEP LINE misses an endpoint or reverses its authored sense",
        )?;
    }
    for &fi in &shell.faces {
        let face = d.args(fi, "ADVANCED_FACE", 4)?;
        let plane = d.args(face[2].id()?, "PLANE", 2)?;
        let axis = plane[1].id()?;
        let frame = d.args(axis, "AXIS2_PLACEMENT_3D", 4)?;
        let origin = model_triple(d, frame[1].id()?, "CARTESIAN_POINT")?;
        let n = model_triple(d, frame[2].id()?, "DIRECTION")?;
        let x = model_triple(d, frame[3].id()?, "DIRECTION")?;
        let native = d.frame(axis, 1.)?;
        vec_ok(native.normal)?;
        vec_ok(native.x_axis)?;
        check(
            dot(x, n) == Equal
                && dot(n, native.normal) == Greater
                && parallel(native.normal, n)
                && parallel(native.x_axis, x)
                && dot(x, native.x_axis) == Greater,
            "convex STEP frame cannot retain the authored plane and tangent",
        )?;
        let outside = if face[3].sense()? == Orientation::Forward {
            Greater
        } else {
            Less
        };
        let bound = d.args(face[1].refs()?[0], "FACE_OUTER_BOUND", 3)?;
        let loop_ = d.args(bound[1].id()?, "EDGE_LOOP", 2)?;
        let mut incident = BTreeSet::new();
        for use_ in loop_[1].refs()? {
            let row = d.args(use_, "ORIENTED_EDGE", 5)?;
            let e = d.args(row[3].id()?, "EDGE_CURVE", 5)?;
            let start = e[if row[4].sense()? == Orientation::Forward {
                1
            } else {
                2
            }]
            .id()?;
            check(incident.insert(start), "convex STEP ring repeats a vertex")?;
        }
        for (&v, &p) in &vertices {
            let side = dot(diff(p, origin)?, n);
            check(
                if incident.contains(&v) {
                    side == Equal
                } else {
                    side == outside.reverse()
                },
                "raw convex support does not contain its own face or enclose its shell",
            )?;
        }
        for &p in others {
            check(
                dot(diff(p, origin)?, n) == outside.reverse(),
                "raw void not strictly inside outer convex halfspaces",
            )?;
        }
    }
    Ok(())
}

pub(super) fn certify_raw(d: &Data, plan: &SealedVoidPlan, scale: f64) -> R<()> {
    // Non-metre files require a separate exact conversion certificate; never
    // infer source incidence from rounded, post-conversion coordinates.
    check(
        scale == 1.,
        "general convex STEP void presently requires metre units",
    )?;
    let inner = plan
        .void_element
        .vertices
        .iter()
        .map(|&v| vertex(d, v))
        .collect::<R<Vec<_>>>()?;
    owned_shell(d, &plan.outer, &inner)?;
    owned_shell(d, &plan.void_element, &[])
}
#[cfg(test)]
#[path = "step_convex_shell_tests.rs"]
mod tests;
