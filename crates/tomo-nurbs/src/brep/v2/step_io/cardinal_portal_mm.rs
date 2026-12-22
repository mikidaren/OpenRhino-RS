//! Explicit, bounded whole-millimetre planar portal exchange profile.
//! Standard STEP SI millimetres, and a representation context identifier to
//! distinguish this exact native integer reconstruction from legacy readers.
use super::syntax::{Data, Val};
use super::*;
use crate::brep::v2::fillet::planar_wall_opening::{move_planar_wall_opening, recode_wall_step_mm};
pub(super) const MARKER: &str = "tomo.cardinal-portal-mm/1";
fn rectangle(body: &BrepBodyV2, loop_id: &LoopId) -> R<()> {
    let l = body
        .loops
        .iter()
        .find(|l| &l.id == loop_id)
        .ok_or_else(|| err("portal loop missing"))?;
    check(
        l.coedges.len() == 4,
        "requires four straight rectangle sides",
    )?;
    let mut points = Vec::new();
    for id in &l.coedges {
        let c = body
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| err("portal coedge missing"))?;
        let PCurve2D::Line { start, end, domain } = &c.pcurve else {
            return Err(err("nonlinear portal chart"));
        };
        check(
            *domain == UNIT && start != end && ((start[0] == end[0]) != (start[1] == end[1])),
            "portal rectangle chart not cardinal unit line",
        )?;
        points.push(*start);
    }
    let u0 = points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let u1 = points
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let v0 = points.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let v1 = points
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    check(
        u1 > u0
            && v1 > v0
            && [[u0, v0], [u0, v1], [u1, v0], [u1, v1]]
                .iter()
                .all(|p| points.iter().filter(|q| *q == p).count() == 1),
        "portal loop not a unique rectangle",
    )
}
fn certify_integer(body: &BrepBodyV2) -> R<()> {
    check(
        body.shells.len() == 1
            && body.shells[0].kind == ShellKind::Outer
            && (
                body.vertices.len(),
                body.edges.len(),
                body.coedges.len(),
                body.faces.len(),
                body.loops.len(),
            ) == (16, 24, 48, 10, 12),
        "requires one exact rectangular stock with single planar portal",
    )?;
    check(
        body.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }) && e.domain == UNIT)
            && body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. })),
        "requires planar cardinal chart supports and unit straight mother edges",
    )?;
    let outer = body
        .faces
        .iter()
        .map(|f| {
            f.outer_loop
                .as_ref()
                .ok_or_else(|| err("portal face lacks outer loop"))
        })
        .collect::<R<Vec<_>>>()?;
    for l in outer {
        rectangle(body, l)?;
    }
    let caps = body
        .faces
        .iter()
        .filter(|f| !f.inner_loops.is_empty())
        .collect::<Vec<_>>();
    check(
        caps.len() == 2 && caps.iter().all(|f| f.inner_loops.len() == 1),
        "requires exactly two paired portal cap rings",
    )?;
    for cap in &caps {
        rectangle(body, &cap.inner_loops[0])?;
    }
    // Existing native cutter replay certifies ring pairing and jamb ownership,
    // heals the hole and re-cuts it in a private scratch body, preserving IDs.
    let attempts = [(caps[0], caps[1]), (caps[1], caps[0])];
    let certified = attempts
        .into_iter()
        .filter(|(e, x)| {
            move_planar_wall_opening(body, &e.id, &x.id, &e.inner_loops[0], [0., 0.], 1e-6)
                .is_ok_and(|p| p.body == *body)
        })
        .count();
    check(
        certified == 1,
        "portal cutter replay did not uniquely certify the original body",
    )
}
pub(super) fn into_integer(body: &BrepBodyV2) -> R<BrepBodyV2> {
    super::super::validate::validate(body, 1e-9)?;
    let grid = recode_wall_step_mm(body, true)?;
    certify_integer(&grid)?;
    Ok(grid)
}
pub(super) fn into_metric(body: &BrepBodyV2) -> R<BrepBodyV2> {
    certify_integer(body)?;
    let metric = recode_wall_step_mm(body, false)?;
    super::super::validate::validate(&metric, 1e-9)?;
    Ok(metric)
}
fn is_marker(part: &Val) -> bool {
    matches!(part,Val::Call(k,args) if k=="REPRESENTATION_CONTEXT" && args.first().is_some_and(|p|p.string().ok()==Some(MARKER)))
}
fn marker_count(v: &Val) -> usize {
    if is_marker(v) {
        1
    } else {
        v.list()
            .map_or(0, |parts| parts.iter().filter(|p| is_marker(p)).count())
    }
}
// The writer emits integer coordinates and vector magnitudes as ordinary
// decimal STEP atoms. Require an exact integer lexical representation, not a
// rounded f64 alias (e.g. 3300.00000000000000001 is not an integer).
fn literal_integer(v: &Val) -> R<()> {
    let s = v.atom()?;
    let s = s
        .strip_prefix('-')
        .or_else(|| s.strip_prefix('+'))
        .unwrap_or(s);
    let (whole, fraction) = s.split_once('.').unwrap_or((s, ""));
    check(
        !whole.is_empty()
            && whole.bytes().all(|b| b.is_ascii_digit())
            && fraction.bytes().all(|b| b == b'0')
            && whole.parse::<u64>().is_ok_and(|n| n <= 1 << 26),
        "noninteger or out-of-range native millimetre STEP atom",
    )
}
pub(super) fn declared(d: &Data, context: u64, scale: f64, open: bool, sealed: bool) -> R<bool> {
    let count = d.0.values().map(marker_count).sum::<usize>();
    if count == 0 {
        return Ok(false);
    }
    let ctx = d.get(context)?.list()?;
    let contexts = ctx
        .iter()
        .filter(|p| p.is("REPRESENTATION_CONTEXT"))
        .collect::<Vec<_>>();
    check(
        count == 1
            && contexts.len() == 1
            && is_marker(contexts[0])
            && contexts[0].args("REPRESENTATION_CONTEXT", 2)?[1].string()? == "3D"
            && scale == 0.001
            && !open
            && !sealed,
        "invalid native millimetre portal representation context",
    )?;
    for v in d.0.values() {
        if v.is("CARTESIAN_POINT") || v.is("DIRECTION") {
            let kind = if v.is("CARTESIAN_POINT") {
                "CARTESIAN_POINT"
            } else {
                "DIRECTION"
            };
            let row = v.args(kind, 2)?[1].list()?;
            check(
                row.len() == 3,
                "portal coordinate or direction must be a triple",
            )?;
            for x in row {
                literal_integer(x)?;
            }
            if kind == "DIRECTION" {
                check(
                    row.iter()
                        .filter(|x| x.real().is_ok_and(|v| v != 0.))
                        .count()
                        == 1,
                    "portal direction must be exactly cardinal",
                )?;
            }
        } else if v.is("VECTOR") {
            literal_integer(&v.args("VECTOR", 3)?[2])?;
        } else if v.is("CARTESIAN_TRANSFORMATION_OPERATOR_3D") {
            let args = v.args("CARTESIAN_TRANSFORMATION_OPERATOR_3D", 8)?;
            literal_integer(&args[6])?;
            check(
                args[6].real()? == 1.,
                "portal placement scale must be exactly one",
            )?;
        }
        for kind in [
            "PCURVE",
            "SURFACE_CURVE",
            "SEAM_EDGE",
            "TRIMMED_CURVE",
            "SURFACE_OF_REVOLUTION",
            "B_SPLINE_SURFACE_WITH_KNOTS",
            "CIRCLE",
            "ELLIPSE",
        ] {
            check(
                !v.is(kind),
                "native mm portal requires ordinary planar and line entities",
            )?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        fillet::planar_wall_opening::{cut_planar_wall_opening_mm, move_planar_wall_opening_mm},
        primitives::create_box,
    };
    #[test]
    fn original_dimensional_wall_portal_before_after_roundtrips_exact_native_records() {
        let initial = create_box(
            BodyId("W0".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            8.,
            0.2,
            3.6,
        )
        .unwrap();
        let entry = FaceId("f3".into());
        let exit = FaceId("f2".into());
        let rim = LoopId("W0-window".into());
        let before = cut_planar_wall_opening_mm(
            &initial,
            &entry,
            &exit,
            &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
            rim.clone(),
            1e-9,
        )
        .unwrap()
        .body;
        let after = move_planar_wall_opening_mm(&before, &entry, &exit, &rim, [0, 600], 1e-9)
            .unwrap()
            .body;
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            for body in [&before, &after] {
                let raw = super::super::write_step(body, schema).unwrap();
                assert_eq!(super::super::read_step(&raw).unwrap(), *body);
                let parsed = super::super::parse(&raw).unwrap();
                let rep = parsed
                    .args(
                        parsed.unique("ADVANCED_BREP_SHAPE_REPRESENTATION").unwrap(),
                        "ADVANCED_BREP_SHAPE_REPRESENTATION",
                        3,
                    )
                    .unwrap();
                let context = rep[2].id().unwrap();
                assert_eq!(parsed.scale(context).unwrap(), 0.001);
                assert!(declared(&parsed, context, 0.001, false, false).unwrap());
                assert_eq!(
                    super::super::write_step(&super::super::read_step(&raw).unwrap(), schema)
                        .unwrap(),
                    raw
                );
            }
            let mut placed = after.clone();
            placed.placement = RigidPlacement::try_from(Plane {
                origin: Vec3::new(0., 6., 0.),
                ..Plane::xy()
            })
            .unwrap();
            let placed_raw = super::super::write_step(&placed, schema).unwrap();
            assert_eq!(super::super::read_step(&placed_raw).unwrap(), placed);
            let raw = super::super::write_step(&after, schema).unwrap();
            let invalid = raw.replacen("3300.", "3300.00000000000000001", 1);
            assert_ne!(invalid, raw);
            assert!(super::super::read_step(&invalid).is_err());
            let invalid = raw.replacen("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT($,.METRE.)", 1);
            assert!(super::super::read_step(&invalid).is_err());
            let cold = super::super::read_step(&raw).unwrap();
            let cold_moved =
                move_planar_wall_opening_mm(&cold, &entry, &exit, &rim, [0, 100], 1e-9)
                    .unwrap()
                    .body;
            assert_eq!(
                cold_moved,
                move_planar_wall_opening_mm(&after, &entry, &exit, &rim, [0, 100], 1e-9)
                    .unwrap()
                    .body
            );
        }
    }
}
