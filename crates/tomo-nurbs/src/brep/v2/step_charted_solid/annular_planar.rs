//! Cardinal planar shells with holes and explicitly directed UV lines.
//! Authored binary64 directions and trims are part of the chart, even when
//! a recomputed chart would lift onto the same model edges within tolerance.
use super::*;

/// A representation-item name declares the raw direct-cross UV convention.
/// All positions, masters and face-owned charts remain standard STEP entities.
pub(super) const AXIS_NAME: &str = "TOMO3D cardinal planar UV";

fn cardinal_frame(f: Plane) -> bool {
    let axis = |v: Vec3| [v.x, v.y, v.z].into_iter().filter(|&d| d != 0.).count() == 1;
    axis(f.normal)
        && axis(f.x_axis)
        && axis(f.y_axis)
        && f.normal.cross(f.x_axis) == f.y_axis
        && RigidPlacement::try_from(f).is_ok()
}

pub(in crate::brep::v2::step_io) fn candidate(b: &BrepBodyV2) -> bool {
    (matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || nested_line_prism_void::candidate(b))
        && b.faces.iter().any(|f| !f.inner_loops.is_empty())
        && b.faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { frame } if cardinal_frame(frame)))
}

pub(super) fn source_hint(d: &Data, faces: &[u64]) -> R<bool> {
    let mut owned = BTreeSet::new();
    let mut inner = false;
    for &id in faces {
        let face = d.args(id, "ADVANCED_FACE", 4)?;
        let support = d.get(face[2].id()?)?;
        if support.is("PLANE") {
            let axis = support.args("PLANE", 2)?[1].id()?;
            let a = d.args(axis, "AXIS2_PLACEMENT_3D", 4)?;
            if a[0].string().ok() == Some(AXIS_NAME) {
                check(owned.insert(axis), "shared cardinal planar chart axis")?;
                for b in face[1].refs()? {
                    inner |= d.get(b)?.is("FACE_BOUND");
                }
            }
        }
    }
    if owned.is_empty() {
        return Ok(false);
    }
    let marked: BTreeSet<_> =
        d.0.iter()
            .filter_map(|(&id, v)| {
                if !v.is("AXIS2_PLACEMENT_3D") {
                    return None;
                }
                let a = v.args("AXIS2_PLACEMENT_3D", 4).ok()?;
                (a[0].string().ok()? == AXIS_NAME).then_some(id)
            })
            .collect();
    check(
        inner && owned.len() == faces.len() && owned == marked,
        "cardinal annular UV requires every owned planar chart and an inner bound",
    )?;
    Ok(true)
}

pub(super) fn frame_in(d: &Data, surface: u64, scale: f64) -> R<Plane> {
    let axis = d.args(surface, "PLANE", 2)?[1].id()?;
    let a = d.args(axis, "AXIS2_PLACEMENT_3D", 4)?;
    let origin = d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
    let normal = d.triple(a[2].id()?, "DIRECTION")?;
    let x_axis = d.triple(a[3].id()?, "DIRECTION")?;
    let frame = Plane {
        origin,
        normal,
        x_axis,
        y_axis: normal.cross(x_axis),
    };
    check(
        cardinal_frame(frame),
        "invalid authored cardinal planar UV basis",
    )?;
    Ok(frame)
}

// The common native validator checks every owned ring, signed orientation,
// reciprocal twin and actual UV-to-master lift at its ordinary tolerance.
// Additionally, these exact records must survive this exchange encoding:
// unit finite line masters and the declared domain given by actual UV bounds.
pub(super) fn certify_records(b: &BrepBodyV2) -> R<()> {
    check(
        candidate(b),
        "expected a cardinal planar material shell with hole bounds",
    )?;
    let vertices: BTreeMap<_, _> = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, &c.pcurve)).collect();
    for e in &b.edges {
        check(
            matches!(e.curve, Curve3D::Line { start, end }
                if e.domain == UNIT && vertices.get(&e.start) == Some(&start)
                    && vertices.get(&e.end) == Some(&end)),
            "cardinal planar UV requires authored unit LINE masters at their vertices",
        )?;
    }
    for f in &b.faces {
        let mut pcurves = Vec::new();
        for id in f.outer_loop.iter().chain(&f.inner_loops) {
            for id in &loops
                .get(id)
                .ok_or_else(|| err("missing cardinal planar bound"))?
                .coedges
            {
                let p = *coedges
                    .get(id)
                    .ok_or_else(|| err("missing cardinal planar pcurve"))?;
                check(
                    matches!(p, PCurve2D::Line { domain, .. } if *domain == UNIT),
                    "cardinal planar UV requires actual directed unit LINE trims",
                )?;
                pcurves.push(p);
            }
        }
        check(
            super::read_impl::limits(pcurves.into_iter())? == f.domain,
            "cardinal planar UV must preserve the authored domain",
        )?;
    }
    Ok(())
}
