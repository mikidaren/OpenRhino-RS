//! Spatial Join for mixed analytic edges and exact open splines.
use super::*;
use crate::brep::v2::deterministic_curve_angles as angles;
use crate::{curve_ops_r6::nurbs_join_clamped_c0, ControlPoint, NurbsCurve};
use tomo_geom::Plane;

pub(super) fn joined(
    session: &KernelSessionV2,
    ids: &[EntityIdV2],
    closed: bool,
) -> Result<Option<Curve3D>> {
    let mut sources = Vec::with_capacity(ids.len());
    let (mut line, mut arc, mut nurbs) = (false, false, false);
    for id in ids {
        let Some(KernelEntityV2::Curve { curve, .. }) = session.entity(id) else {
            return Ok(None);
        };
        match curve {
            Curve3D::Line { .. } => line = true,
            Curve3D::Arc { .. } => arc = true,
            Curve3D::NurbsCurve { curve } if !curve.closed => nurbs = true,
            _ => return Ok(None),
        }
        sources.push(curve);
    }
    if !(nurbs || line && arc) {
        return Ok(None); // Preserve the established pure-arc route.
    }
    let mut pieces: Vec<_> = sources.iter().map(|curve| {
        match *curve {
            Curve3D::Line { start, end } => Ok(NurbsCurve::line(*start, *end)),
            Curve3D::Arc { frame, radius, angles } => arc_spline(*frame, *radius, *angles),
            Curve3D::NurbsCurve { curve } => Ok(curve.clone()),
            _ => unreachable!(),
        }
    }).collect::<Result<_>>()?;
    let ends = pieces.iter().map(|c| {
        let p = c.degree;
        let n = c.control_points.len();
        let (a, b) = c.domain();
        if !c.knots[..=p].iter().all(|&k| k == a) || !c.knots[n..].iter().all(|&k| k == b) {
            return Err(invalid("exact Join requires clamped spline endpoints"));
        }
        Ok([c.control_points[0].pos, c.control_points[n-1].pos])
    }).collect::<Result<Vec<_>>>()?;
    let orient = |first_reversed, weld| {
        let [a,b] = ends[0];
        let (start,mut end) = if first_reversed { (b,a) } else { (a,b) };
        let meets = |a: Vec3,b: Vec3| a == b || weld && a.distance(b) <= GEOMETRY_TOLERANCE;
        let mut sense = vec![first_reversed];
        for &[a,b] in &ends[1..] {
            // An exact endpoint wins. Two near alternatives are not a unique weld.
            let reverse = if end == a { false } else if end == b { true } else {
                match (meets(end,a),meets(end,b)) {
                    (true,false) => false,
                    (false,true) => true,
                    _ => return None,
                }
            };
            sense.push(reverse);
            end = if reverse { a } else { b };
        }
        (!closed || meets(start,end)).then_some(sense)
    };
    let forward = ends.windows(2).all(|ab| ab[0][1] == ab[1][0]);
    let mut sense = None;
    for weld in [false,true] {
        match (orient(false,weld), orient(true,weld)) {
            (Some(s),None) | (None,Some(s)) => { sense = Some(s); break; }
            (Some(s),Some(_)) if forward => { sense = Some(s); break; }
            // On a closed chain both orientations may be the same cycle.
            // Certify its endpoint graph before retaining the first pick.
            (Some(_),Some(_)) if closed => break,
            (Some(_),Some(_)) => return Err(invalid("ambiguous ordered Join")),
            (None,None) => (),
        }
    }
    let sense = match sense {
        Some(sense) => sense,
        None => {
            // Leave every already-supported ordered witness unchanged. Only
            // an unsorted selection needs the endpoint graph.
            let chain = endpoint_chain(&ends, closed)?;
            let mut unused = pieces.into_iter().zip(sources).map(Some).collect::<Vec<_>>();
            (pieces, sources) = chain.iter().map(|&(i, _)| unused[i].take().unwrap()).unzip();
            chain.into_iter().map(|(_, reverse)| reverse).collect()
        }
    };
    for (curve,&reverse) in pieces.iter_mut().zip(&sense) {
        if reverse { *curve = curve.reverse(); }
    }
    let count = pieces.len();
    for i in 0..(if closed { count } else { count-1 }) {
        let j = (i+1)%count;
        let a = pieces[i].control_points.last().unwrap().pos;
        let b = pieces[j].control_points[0].pos;
        if a == b { continue; }
        let seam = match (sources[i],sources[j]) {
            // Keep a curved support fixed if the other piece is a line.
            (Curve3D::Line { .. },Curve3D::Arc { .. } | Curve3D::NurbsCurve { .. }) => b,
            (Curve3D::Arc { .. } | Curve3D::NurbsCurve { .. },Curve3D::Line { .. }) => a,
            _ => a + (b-a)*0.5,
        };
        // Moving one endpoint pole by this displacement moves no point
        // of its positive rational spline any farther. No bridge is added.
        pieces[i].control_points.last_mut().unwrap().pos = seam;
        pieces[j].control_points[0].pos = seam;
    }
    for (i, source) in sources.iter().enumerate() {
        if let Curve3D::Line { start, end } = source {
            let line = if sense[i] { *start - *end } else { *end - *start };
            let direction = pieces[i].control_points[1].pos - pieces[i].control_points[0].pos;
            if direction.dot(line) <= 0. || direction.length() <= GEOMETRY_TOLERANCE {
                return Err(invalid("Join weld collapses a source line"));
            }
        }
    }
    let curve = nurbs_join_clamped_c0(pieces, closed).map_err(BrepV2Error::from)?;
    Ok(Some(Curve3D::NurbsCurve { curve }))
}

fn endpoint_chain(ends: &[[Vec3; 2]], closed: bool) -> Result<Vec<(usize, bool)>> {
    let points = ends.iter().flatten().copied().collect::<Vec<_>>();
    let mut links = vec![None; points.len()];
    for exact in [true, false] {
        let mut pairs = vec![None; points.len()];
        for (i, &a) in points.iter().enumerate() {
            if links[i].is_some() { continue; }
            for (j, &b) in points.iter().enumerate().skip(i + 1) {
                if i / 2 == j / 2 || links[j].is_some() { continue; }
                let meets = if exact { a == b } else { a.distance(b) <= GEOMETRY_TOLERANCE };
                if meets && (pairs[i].replace(j).is_some() || pairs[j].replace(i).is_some()) {
                    return Err(invalid("Join endpoint has more than one possible continuation"));
                }
            }
        }
        for (link, pair) in links.iter_mut().zip(pairs) {
            if pair.is_some() { *link = pair; }
        }
    }
    let free = links.iter().enumerate().filter_map(|(i, next)| next.is_none().then_some(i)).collect::<Vec<_>>();
    let disconnected = || invalid("Join endpoints do not form one connected chain at model tolerance");
    // For an open chain start at the earlier picked free end. For a ring
    // start with the first picked curve in its authored direction.
    let start = match free.as_slice() {
        [] => 0,
        [first, _] if !closed => *first,
        _ => return Err(disconnected()),
    };
    let mut visited = vec![false; ends.len()];
    let mut chain = Vec::with_capacity(ends.len());
    let mut next = Some(start);
    for _ in ends {
        let entry = next.ok_or_else(disconnected)?;
        if std::mem::replace(&mut visited[entry / 2], true) { return Err(disconnected()); }
        chain.push((entry / 2, entry % 2 != 0));
        next = links[entry ^ 1];
    }
    if next != free.is_empty().then_some(start) { return Err(disconnected()); }
    Ok(chain)
}

fn arc_spline(frame: Plane, radius: f64, range: crate::brep::v2::ParameterRange) -> Result<NurbsCurve> {
    let sweep = range.max - range.min;
    let spans = (sweep / std::f64::consts::FRAC_PI_2).ceil() as usize;
    let (s, c) = angles::sin_cos(range.min);
    let x = frame.x_axis * c + frame.y_axis * s;
    let y = frame.y_axis * c - frame.x_axis * s;
    let authored = |t| {
        let (s, c) = angles::sin_cos(t);
        checked_arc_point(frame.origin, frame.x_axis * (radius * c), frame.y_axis * (radius * s))
    };
    // Work in relative radians so even a short span at a large authored
    // phase keeps its true sagitta. These poles and weights are replayed
    // bitwise on cold open; never delegate their trig to the host.
    let pole = |t, weight| {
        let (s, c) = angles::sin_cos(t);
        checked_arc_point(frame.origin, x * (radius * (c / weight)), y * (radius * (s / weight)))
    };
    let mut knots = vec![0.; 3];
    let mut controls = vec![ControlPoint::unweighted(authored(range.min)?)];
    for i in 0..spans {
        let a = sweep * (i as f64 / spans as f64);
        let b = sweep * ((i + 1) as f64 / spans as f64);
        let half = (b - a) * 0.5;
        let weight = angles::sin_cos(half).1;
        controls.push(ControlPoint::new(pole(a + half, weight)?, weight));
        let end = if i + 1 == spans {
            authored(range.max)?
        } else {
            let knot = (i + 1) as f64 / spans as f64;
            knots.extend([knot, knot]);
            pole(b, 1.)?
        };
        controls.push(ControlPoint::unweighted(end));
    }
    knots.extend([1.; 3]);
    NurbsCurve::new(2, knots, controls, false).map_err(|e| BrepV2Error::from(e).into())
}

/// As in DupEdge, test the lost part of baking the origin into each
/// analytic spline pole. The radius remains a local quantity until here.
fn checked_arc_point(origin: Vec3, x: Vec3, y: Vec3) -> Result<Vec3> {
    // Keep the original evaluation order for exact checkpoint replay.
    let shifted = origin + x;
    let world = shifted + y;
    // FastTwoSum with the larger term first; the error of the two
    // additions is the sum of their discarded components.
    let residual = |a: f64, b: f64, sum: f64| {
        if a.abs() >= b.abs() { b - (sum - a) } else { a - (sum - b) }
    };
    let axis_error = |a, b, c, first, sum| residual(a,b,first) + residual(first,c,sum);
    let error = angles::radial_distance(
        angles::radial_distance(
            axis_error(origin.x,x.x,y.x,shifted.x,world.x),
            axis_error(origin.y,x.y,y.y,shifted.y,world.y),
        ),
        axis_error(origin.z,x.z,y.z,shifted.z,world.z),
    );
    if !(error <= GEOMETRY_TOLERANCE) {
        return Err(invalid("Join cannot bake this arc into world-space poles at model precision"));
    }
    Ok(world)
}
