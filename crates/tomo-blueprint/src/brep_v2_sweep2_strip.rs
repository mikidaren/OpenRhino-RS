//! A native, thickened planar sweep bounded by two supported rail curves.
//! Section widths can vary along the path because the rails are independent.
use super::*;

const TOL: f64 = 1e-9;

struct Rail {
    segment: ProfileSegment,
    start: [f64; 2],
    end: [f64; 2],
}

fn arc_point(frame: Plane, radius: f64, angle: f64) -> Vec3 {
    frame.point_at(radius * angle.cos(), radius * angle.sin())
}

fn straight_profile(curve: Curve3D, node: &str) -> Result<(Vec3, Vec3)> {
    match curve {
        Curve3D::Line { start, end } => Ok((start, end)),
        Curve3D::NurbsCurve { curve } if curve.degree == 1 && curve.control_points.len() == 2 =>
            Ok((curve.start_point(), curve.end_point())),
        _ => Err(bad(node, "The thickened rail strip needs straight end sections.")),
    }
}

fn chart(left: &Curve3D, right: &Curve3D, node: &str) -> Result<Plane> {
    let native_frame = |c: &Curve3D| match c {
        Curve3D::Arc { frame, .. } => Some(*frame),
        _ => None,
    };
    if let Some(frame) = native_frame(left).or_else(|| native_frame(right)) {
        return Ok(frame);
    }
    let (a, b) = straight_profile(left.clone(), node)?;
    let (c, d) = straight_profile(right.clone(), node)?;
    let cross = (b - a).cross(c - a);
    let raw_normal = if cross.length() > TOL * a.distance(b) { cross } else { (b - a).cross(d - a) };
    if raw_normal.length() <= TOL * a.distance(b) || a.distance(b) <= TOL {
        return Err(bad(node, "The two rails do not enclose a planar strip."));
    }
    let x_axis = (b - a).normalize();
    let normal = raw_normal.normalize();
    Ok(Plane { origin: a, x_axis, y_axis: normal.cross(x_axis), normal })
}

fn project(p: Vec3, placement: RigidPlacement, node: &str) -> Result<[f64; 2]> {
    let q = placement.local_point(p).map_err(BrepV2Error::from)?;
    if q.z.abs() > TOL || placement.world_point(Vec3::new(q.x, q.y, 0.)).map_err(BrepV2Error::from)?.distance(p) > TOL {
        return Err(bad(node, "For a closed strip, both native rails must share one plane."));
    }
    Ok([q.x, q.y])
}

fn rail(curve: Curve3D, placement: RigidPlacement, reverse: bool, node: &str) -> Result<Rail> {
    match curve {
        Curve3D::Arc { frame: source, radius, angles } => {
            RigidPlacement::try_from(source).map_err(BrepV2Error::from)?;
            let target = placement.frame();
            let center = project(source.origin, placement, node)?;
            if source.normal.cross(target.normal).length() * radius > TOL {
                return Err(bad(node, "For a closed strip, both native rails must share one plane."));
            }
            let flip = if source.normal.dot(target.normal) < 0. { -1. } else { 1. };
            let base = source.x_axis.dot(target.y_axis).atan2(source.x_axis.dot(target.x_axis));
            let (a, b) = if reverse { (angles.max, angles.min) } else { (angles.min, angles.max) };
            let start = project(arc_point(source, radius, a), placement, node)?;
            let end = project(arc_point(source, radius, b), placement, node)?;
            let segment = ProfileSegment::Arc {
                center, radius, start_angle: base + flip * a, sweep_angle: flip * (b - a),
            };
            Ok(Rail { segment, start, end })
        }
        curve => {
            let (mut a, mut b) = straight_profile(curve, node)?;
            if reverse { std::mem::swap(&mut a, &mut b); }
            let start = project(a, placement, node)?;
            let end = project(b, placement, node)?;
            Ok(Rail { segment: ProfileSegment::Line { start, end }, start, end })
        }
    }
}

pub(super) fn thickened(
    r: &mut Resolution<'_>, n: &NodeInstance, id: BodyId, thickness: f64,
) -> Result<BrepBodyV2> {
    let left = native_curve::single(r, n, "rail1")?;
    let right = native_curve::single(r, n, "rail2")?;
    let placement = RigidPlacement::try_from(chart(&left, &right, &n.id)?).map_err(BrepV2Error::from)?;
    let left = rail(left, placement, false, &n.id)?;
    let right = rail(right, placement, true, &n.id)?;
    if let Some(sections) = native_curve::optional(r, n, "profiles", "curves")? {
        let endpoints = [(left.start, right.end), (left.end, right.start)];
        if sections.curves.len() > endpoints.len() {
            return Err(bad(&n.id, "Use only the beginning and end straight sections to close this strip."));
        }
        for (section, (start, end)) in sections.curves.into_iter().zip(endpoints) {
            let (a, b) = straight_profile(section, &n.id)?;
            let close = |[x,y]:[f64;2], [u,v]:[f64;2]| (x-u).hypot(y-v) <= TOL;
            if !close(project(a, placement, &n.id)?, start) || !close(project(b, placement, &n.id)?, end) {
                return Err(bad(&n.id, "Each end section must join the two rails in rail order."));
            }
        }
    }
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            left.segment, ProfileSegment::Line { start: left.end, end: right.start },
            right.segment, ProfileSegment::Line { start: right.end, end: left.start },
        ],
        holes: vec![],
    };
    let mut body = sweep_extrude::create_extrude_profile(id, &profile, Vec3::unit_z() * thickness, TOL)?;
    body.placement = placement;
    Ok(body)
}
