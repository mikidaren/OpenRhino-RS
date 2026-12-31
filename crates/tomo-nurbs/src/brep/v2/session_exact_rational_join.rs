//! Spatial Join for mixed analytic edges and exact open splines.
use super::*;
use crate::brep::v2::{deterministic_curve_angles as angles, projection::Dyadic};
use crate::{curve_ops_r6::nurbs_join_clamped_c0, ControlPoint, NurbsCurve};
use tomo_geom::Plane;

pub(super) fn joined(
    session: &KernelSessionV2,
    ids: &[EntityIdV2],
    closed: bool,
) -> Result<Option<Curve3D>> {
    let mut sources = Vec::with_capacity(ids.len());
    let (mut line, mut arc, mut nurbs) = (false, false, false);
    let mut first_arc_support = None;
    let mut compound_arc = false;
    for id in ids {
        let Some(KernelEntityV2::Curve { curve, .. }) = session.entity(id) else {
            return Ok(None);
        };
        match curve {
            Curve3D::Line { .. } => line = true,
            Curve3D::Arc { frame, radius, .. } => {
                arc = true;
                let support = (frame.origin, *radius, frame.normal);
                let (origin, radius, normal) = *first_arc_support.get_or_insert(support);
                compound_arc = compound_arc || origin != support.0 || radius != support.1
                    || !parallel_arc_normals(normal, support.2)?;
            },
            Curve3D::NurbsCurve { curve } if !curve.closed => nurbs = true,
            _ => return Ok(None),
        }
        sources.push(curve);
    }
    if !(nurbs || line && arc || compound_arc) {
        return Ok(None); // Preserve the analytic route for same-support arcs.
    }
    let mut pieces: Vec<_> = sources.iter().map(|curve| {
        match *curve {
            Curve3D::Line { start, end } => Ok(NurbsCurve::line(*start, *end)),
            Curve3D::Arc { frame, radius, angles } => arc_spline(*frame, *radius, *angles),
            Curve3D::NurbsCurve { curve } => {
                let (a, b) = curve.domain();
                let n = curve.control_points.len();
                if curve.knots[..=curve.degree].iter().all(|&k| k == a)
                    && curve.knots[n..].iter().all(|&k| k == b)
                {
                    Ok(curve.clone())
                } else {
                    // Clamp only the active boundary by knot insertion, with
                    // its existing whole-span preservation certificate.
                    super::clamp_spline_ends(curve).map_err(|_| {
                        BrepV2Error::UnsupportedGeometry {
                            operation: "Join",
                            reason: "endpoint clamping cannot preserve the authored spline at model precision".into(),
                        }
                        .into()
                    })
                }
            }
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

/// Arc support is unoriented: antiparallel frame normals describe the same
/// plane. Compare canonical products so rounded cancellation or tiny products
/// cannot flatten a spatial curve, and no exponent alignment is needed.
fn parallel_arc_normals(a: Vec3, b: Vec3) -> Result<bool> {
    if a == b || a == -b {
        return Ok(true);
    }
    let d = Dyadic::from_f64;
    let [ax, ay, az] = [d(a.x)?, d(a.y)?, d(a.z)?];
    let [bx, by, bz] = [d(b.x)?, d(b.y)?, d(b.z)?];
    for (u, v, w, x) in [(ay, bz, az, by), (az, bx, ax, bz), (ax, by, ay, bx)] {
        let (left, right) = (u.mul(v)?, w.mul(x)?);
        if (left.significand, left.exponent()) != (right.significand, right.exponent()) {
            return Ok(false);
        }
    }
    Ok(true)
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

/// Assemble the three already solved line/arc spans of a corner. The
/// connector defines path direction and keeps its exact poles; only a rail
/// endpoint within model tolerance can share a connector pole.
pub(in crate::brep::v2::session) fn join_corner_parts(
    first: &Curve3D,
    connector: &Curve3D,
    last: &Curve3D,
) -> Result<Curve3D> {
    let spline = |part: &Curve3D| match part {
        Curve3D::Line { start, end } => Ok(NurbsCurve::line(*start, *end)),
        Curve3D::Arc { frame, radius, angles } => arc_spline(*frame, *radius, *angles),
        _ => Err(invalid("joined corner requires solved line or circular arc spans")),
    };
    let [mut first, connector, mut last] = [spline(first)?, spline(connector)?, spline(last)?];
    let start = connector.control_points[0].pos;
    let end = connector.control_points.last().unwrap().pos;
    if start.distance(end) <= GEOMETRY_TOLERANCE {
        return Err(invalid("joined corner has a collapsed connector"));
    }
    weld_corner_rail(&mut first, start, false)?;
    weld_corner_rail(&mut last, end, true)?;
    let curve = nurbs_join_clamped_c0(vec![first, connector, last], false).map_err(BrepV2Error::from)?;
    Ok(Curve3D::NurbsCurve { curve })
}

fn weld_corner_rail(rail: &mut NurbsCurve, seam: Vec3, join_at_start: bool) -> Result<()> {
    let a = rail.control_points[0].pos;
    let b = rail.control_points.last().unwrap().pos;
    let end = match (a == seam, b == seam) {
        (true, false) => false,
        (false, true) => true,
        _ => match (a.distance(seam) <= GEOMETRY_TOLERANCE, b.distance(seam) <= GEOMETRY_TOLERANCE) {
            (true, false) => false,
            (false, true) => true,
            _ => return Err(invalid("joined corner needs one matching endpoint on each trimmed rail")),
        },
    };
    let outer = if end { a } else { b };
    if outer.distance(seam) <= GEOMETRY_TOLERANCE {
        return Err(invalid("joined corner would collapse a trimmed rail"));
    }
    if end == join_at_start {
        *rail = rail.reverse();
    }
    let index = if join_at_start { 0 } else { rail.control_points.len() - 1 };
    // With positive rational weights the displacement of the entire rail
    // is bounded by the displacement of this one pole. No bridge is added.
    rail.control_points[index].pos = seam;
    Ok(())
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

#[cfg(test)]
mod corner_join_tests {
    use super::*;
    use crate::brep::v2::{curve_2d::picked_fillet::fillet_picked_arcs, ParameterRange};

    fn exact_chain(first: &Curve3D, connector: &Curve3D, last: &Curve3D) -> NurbsCurve {
        let Curve3D::NurbsCurve { curve } = join_corner_parts(first, connector, last).unwrap() else {
            panic!("joined corner must be one exact curve");
        };
        curve
    }

    #[test]
    fn joins_three_chamfer_lines_at_their_native_setbacks_without_fitting() {
        let p = |x,y| Vec3::new(x,y,9.);
        let a = p(-6.,0.);
        let b = p(-1.,0.);
        let c = p(0.,2.);
        let d = p(0.,5.);
        let line = |start,end| Curve3D::Line { start,end };
        // Both trimmed pieces are authored facing away from the assembled direction.
        let curve = exact_chain(&line(b,a), &line(b,c), &line(d,c));
        assert_eq!(curve.degree,1);
        assert_eq!(curve.domain(),(0.,3.));
        assert!(!curve.closed);
        for (i,[a,b]) in [[a,b],[b,c],[c,d]].into_iter().enumerate() {
            for k in 0..=8 {
                let t = f64::from(k)/8.;
                assert!(curve.evaluate(i as f64+t).distance(a.lerp(b,t)) < 1e-12);
            }
        }
    }

    #[test]
    fn joins_native_spatial_arc_fillet_without_replacing_its_rational_poles() {
        let plane = Plane {
            origin: Vec3::new(12.,-7.,5.),
            x_axis: Vec3::new(0.6,0.8,0.),
            y_axis: Vec3::new(-0.48,0.36,0.8),
            normal: Vec3::new(0.64,-0.48,0.6),
        };
        let arc_frame = Plane { origin: plane.point_at(4.,0.), ..plane };
        let lead = Curve3D::Line { start: plane.point_at(-8.,0.), end: plane.origin };
        let tail = Curve3D::Arc { frame: arc_frame, radius:4., angles:ParameterRange {
            min:std::f64::consts::FRAC_PI_2, max:std::f64::consts::PI,
        }};
        let solved=fillet_picked_arcs(&lead,&tail,[plane.point_at(-4.,0.),arc_frame.point_at(0.,4.)],1.).unwrap();
        let curve = exact_chain(&solved.first,&solved.connector,&solved.second);
        assert_eq!(curve.degree,2);
        assert_eq!(curve.domain(),(0.,3.));
        let Curve3D::Arc{frame,radius,angles}=solved.connector else {panic!("expected analytic tangent arc")};
        let connector = arc_spline(frame,radius,angles).unwrap();
        let lead_end = connector.control_points[0].pos;
        let first = plane.point_at(-8.,0.);
        for k in 0..=32 {
            let t = f64::from(k)/32.;
            assert!(curve.evaluate(t).distance(first.lerp(lead_end,t)) < 1e-12);
            assert!(curve.evaluate(1.+t).distance(connector.evaluate(t)) < 1e-12);
            let tail = curve.evaluate(2.+t)-arc_frame.origin;
            assert!((tail.length()-4.).abs() < 1e-12);
            assert!(tail.dot(plane.normal).abs() < 1e-12);
        }
        assert!(curve.evaluate(3.).distance(arc_frame.point_at(0.,4.)) < 1e-12);
        let joined_arc = curve.subcurve(1.,2.).unwrap();
        assert_eq!(joined_arc.control_points,connector.control_points);
        for seam in [1.,2.] {
            let before = curve.derivative(seam-1e-8).normalize();
            let after = curve.derivative(seam+1e-8).normalize();
            assert!(before.distance(after) < 1e-7);
        }
    }

    #[test]
    fn keeps_both_circular_rails_on_their_own_supports() {
        let p = |x,y| Vec3::new(x,y,5.);
        let a = Plane { origin:p(-3.,0.), ..Plane::xy() };
        let b = Plane { origin:p(4.,0.), ..Plane::xy() };
        let arc = |frame,min,max| Curve3D::Arc {
            frame,radius:4.,angles:ParameterRange { min,max },
        };
        let q = std::f64::consts::FRAC_PI_2;
        let solved=fillet_picked_arcs(&arc(a,0.,q),&arc(b,q,2.*q),[p(-3.,4.),p(4.,4.)],1.).unwrap();
        let curve = exact_chain(&solved.first,&solved.connector,&solved.second);
        assert_eq!(curve.degree,2);
        let Curve3D::Arc{frame: center,..}=solved.connector else {panic!("expected an arc connector")};
        for k in 0..=32 {
            let t=f64::from(k)/32.;
            for (u,c,r) in [(t,a.origin,4.),(1.+t,center.origin,1.),(2.+t,b.origin,4.)] {
                assert!((curve.evaluate(u).distance(c)-r).abs()<1e-12);
            }
        }
    }

    #[test]
    fn shares_a_resolvable_seam_but_never_bridges_a_gap_or_an_ambiguous_end() {
        let p = |x,y| Vec3::new(x,y,0.);
        let line = |start,end| Curve3D::Line { start,end };
        let a = p(0.,0.);
        let b = p(2.,2.);
        let connector = line(a,b);
        let tail = line(b,p(2.,5.));
        let fitted = exact_chain(&line(p(-4.,0.),p(-5e-10,0.)),&connector,&tail);
        assert_eq!(fitted.domain(),(0.,3.));
        assert_eq!(fitted.control_points[1].pos,a);
        assert_eq!(fitted.control_points[2].pos,b);
        assert!(join_corner_parts(&line(p(-4.,0.),p(-4e-9,0.)),&connector,&tail).is_err());
        assert!(join_corner_parts(&line(p(-4e-10,0.),p(5e-10,0.)),&connector,&tail).is_err());
        let circle = Curve3D::Circle { frame: Plane::xy(), radius:2. };
        assert!(join_corner_parts(&circle,&connector,&tail).is_err());
    }
}

#[cfg(test)]
mod compound_arc_tests {
    use super::*;
    use crate::brep::v2::{ParameterRange, command::KernelCommandV2 as Cmd};
    use std::f64::consts::{FRAC_PI_2, PI};

    fn v(x: f64, y: f64) -> Vec3 {
        Vec3::new(x, y, 0.)
    }

    fn id(name: &str) -> EntityIdV2 {
        EntityIdV2(name.into())
    }

    fn arc(s: &mut KernelSessionV2, name: &str, origin: Vec3, radius: f64, min: f64, max: f64) {
        s.execute(Cmd::Arc {
            id: id(name),
            placement: RigidPlacement::try_from(Plane { origin, ..Plane::xy() }).unwrap(),
            radius,
            angles: ParameterRange { min, max },
        })
        .unwrap();
    }

    fn join(closed: bool) -> Cmd {
        Cmd::ReplaceExact {
            edit: ExactReplacementV2::Join {
                sources: vec![id("a"), id("b")],
                result: id("joined"),
                chart: KernelLocalPlaneV2 {
                    origin: v(0., 0.),
                    x_axis: Vec3::unit_x(),
                    y_axis: Vec3::unit_y(),
                    normal: Vec3::unit_z(),
                },
                closed,
                object_ids: vec![],
            },
        }
    }

    #[test]
    fn previews_and_joins_tangent_quarter_arcs_of_different_supports() {
        let mut s = KernelSessionV2::new("compound-arc").unwrap();
        arc(&mut s, "a", v(0., 0.), 2., 0., FRAC_PI_2);
        arc(&mut s, "b", v(0., -1.), 3., FRAC_PI_2, PI);
        let revision = s.revision();
        let history = s.history_depths();
        let start_preview = |s: &mut KernelSessionV2| {
            let KernelOutputV2::Preview { lease, .. } = s
                .execute(Cmd::Preview {
                    owner: "compound-arc".into(),
                    base_revision: revision,
                    edit: Box::new(join(false)),
                })
                .unwrap()
                .output
            else {
                panic!("expected a native compound arc preview")
            };
            lease
        };

        let lease = start_preview(&mut s);
        let previewed = s.preview_entity(&lease, &id("joined")).unwrap().unwrap().clone();
        let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } = &previewed
        else {
            panic!("expected one editable exact spline, not a fitted polyline")
        };
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.knots, [0., 0., 0., 1., 1., 2., 2., 2.]);
        let poles = &curve.control_points;
        assert_eq!(poles.len(), 5);
        assert_eq!(curve.evaluate(0.), v(2., 0.));
        // Clamped end poles and the shared double-knot pole must be
        // interpolated exactly; only compare input phase geometry with
        // a roundoff bound, not these representable NURBS coordinates.
        let (seam, end) = (poles[2].pos, poles[4].pos);
        assert_eq!(curve.evaluate(1.), seam);
        assert_eq!(curve.evaluate(2.), end);
        assert_eq!((seam.y, seam.z, end.x, end.z), (2., 0., -3., 0.));
        // Independent high-precision sin/cos of the authored binary64 phases:
        // 2cos(FRAC_PI_2), 3cos(FRAC_PI_2), and 3sin(PI). Bounds cover
        // half the ~6.12e-17 m seam separation and the final PI wrap's
        // ~5.99e-16 m phase-evaluation error plus binary64 addition.
        assert!((seam.x - 1.2246467991473532e-16).abs() < 3.1e-17);
        assert!((seam.x - 1.8369701987210298e-16).abs() < 3.1e-17);
        assert!((end.y + 1. - 3.6739403974420594e-16).abs() < 6.4e-16);
        assert_eq!(
            poles.iter().map(|p| p.weight.to_bits()).collect::<Vec<_>>(),
            [1_f64.to_bits(), 0x3fe6_a09e_667f_3bcc, 1_f64.to_bits(),
             0x3fe6_a09e_667f_3bcc, 1_f64.to_bits()],
        );
        for t in [0.125_f64, 0.25, 0.5, 0.75, 0.875] {
            // Independent rational quarter-circle equation. Both authored
            // supports retain their entire loci, not just the shared endpoint.
            let a = (1. - t).powi(2);
            let b = std::f64::consts::SQRT_2 * t * (1. - t);
            let c = t * t;
            let d = a + b + c;
            let x = (a + b) / d;
            let y = (b + c) / d;
            assert!(curve.evaluate(t).distance(v(2. * x, 2. * y)) < 1e-12);
            assert!(curve.evaluate(1. + t).distance(v(-3. * y, -1. + 3. * x)) < 1e-12);
        }
        for tangent in [poles[2].pos - poles[1].pos, poles[3].pos - poles[2].pos] {
            assert!(tangent.x < 0. && tangent.y.abs() < 1e-12 && tangent.z == 0.);
        }
        assert_eq!(s.revision(), revision);
        assert_eq!(s.history_depths(), history);
        assert!(s.entity(&id("a")).is_some() && s.entity(&id("b")).is_some());
        assert!(s.entity(&id("joined")).is_none());
        s.execute(Cmd::CancelPreview { lease }).unwrap();
        assert_eq!(s.revision(), revision);
        assert_eq!(s.history_depths(), history);

        let lease = start_preview(&mut s);
        s.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(s.revision(), revision + 1);
        assert_eq!(s.history_depths().0, history.0 + 1);
        assert_eq!(s.entity(&id("joined")), Some(&previewed));
        assert!(s.entity(&id("a")).is_none() && s.entity(&id("b")).is_none());
        s.execute(Cmd::Undo {}).unwrap();
        assert!(s.entity(&id("a")).is_some() && s.entity(&id("b")).is_some());
        assert!(s.entity(&id("joined")).is_none());
        s.execute(Cmd::Redo {}).unwrap();
        assert_eq!(s.entity(&id("joined")), Some(&previewed));
    }

    #[test]
    fn same_support_quarters_still_coalesce_to_an_analytic_arc() {
        let mut s = KernelSessionV2::new("analytic-arc-join").unwrap();
        arc(&mut s, "a", v(0., 0.), 2., 0., FRAC_PI_2);
        arc(&mut s, "b", v(0., 0.), 2., FRAC_PI_2, PI);
        s.execute(join(false)).unwrap();
        let KernelEntityV2::Curve { curve: Curve3D::Arc { radius, angles, .. }, .. } =
            s.entity(&id("joined")).unwrap()
        else {
            panic!("same support must keep the existing analytic arc representation")
        };
        assert_eq!((*radius, angles.min, angles.max), (2., 0., PI));
    }

    #[test]
    fn joins_perpendicular_same_center_quarter_arcs_with_an_exact_g0_seam() {
        let mut s = KernelSessionV2::new("spatial-arc-join").unwrap();
        let x = Vec3::unit_x();
        let y = Vec3::unit_y();
        let z = Vec3::unit_z();
        // In both authored frames the shared +Y endpoint is at angle zero,
        // which the rational path evaluates exactly. A must reverse.
        for (name, side) in [("a", x), ("b", z)] {
            s.execute(Cmd::Arc {
                id: id(name),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::zero(),
                    x_axis: y,
                    y_axis: side,
                    normal: y.cross(side),
                })
                .unwrap(),
                radius: 2.,
                angles: ParameterRange { min: 0., max: FRAC_PI_2 },
            })
            .unwrap();
        }
        s.execute(join(false)).unwrap();
        let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } =
            s.entity(&id("joined")).unwrap()
        else {
            panic!("noncoplanar arcs require one exact spatial spline")
        };
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.knots, [0., 0., 0., 1., 1., 2., 2., 2.]);
        assert_eq!(curve.control_points[2].pos, y * 2.);
        assert_eq!(curve.evaluate(1.), y * 2.);
        // Independent high-precision cosine of the binary64 pi/2
        // phase, multiplied by exactly two. Only angle zero is a
        // mathematically exact cardinal coordinate in this fixture.
        let outer_y = f64::from_bits(0x3ca1_a626_3314_5c07);
        assert_eq!(curve.evaluate(0.), x * 2. + y * outer_y);
        assert_eq!(curve.evaluate(2.), z * 2. + y * outer_y);
        assert_eq!(
            curve.control_points.iter().map(|p| p.weight.to_bits()).collect::<Vec<_>>(),
            [1_f64.to_bits(), 0x3fe6_a09e_667f_3bcc, 1_f64.to_bits(),
             0x3fe6_a09e_667f_3bcc, 1_f64.to_bits()],
        );
        let expected = |t: f64| {
            let a = (1. - t).powi(2);
            let b = std::f64::consts::SQRT_2 * t * (1. - t);
            let c = t * t;
            let d = a + b + c;
            (2. * (a + b) / d, 2. * (b + c) / d)
        };
        for t in [0.125, 0.25, 0.5, 0.75, 0.875] {
            let (u, v) = expected(t);
            assert!(curve.evaluate(t).distance(x * u + y * v) < 1e-12);
            assert!(curve.evaluate(1. + t).distance(y * u + z * v) < 1e-12);
        }
        let poles = &curve.control_points;
        let incoming = poles[2].pos - poles[1].pos;
        let outgoing = poles[3].pos - poles[2].pos;
        assert!(incoming.distance(x * -2.) < 1e-12 && outgoing.distance(z * 2.) < 1e-12);
        assert!(incoming.dot(outgoing).abs() < 1e-12);
        assert!(s.entity(&id("a")).is_none() && s.entity(&id("b")).is_none());
        assert_eq!(s.entities().count(), 1);
    }

    #[test]
    fn opposite_normal_same_support_quarters_keep_the_analytic_arc() {
        let mut s = KernelSessionV2::new("opposite-normal-arc-join").unwrap();
        arc(&mut s, "a", v(0., 0.), 2., 0., FRAC_PI_2);
        // Physical support is identical; reversing B makes its chart interval
        // continue A. Join must not replace the prior analytic representation.
        s.execute(Cmd::Arc {
            id: id("b"),
            placement: RigidPlacement::try_from(Plane {
                y_axis: -Vec3::unit_y(),
                normal: -Vec3::unit_z(),
                ..Plane::xy()
            })
            .unwrap(),
            radius: 2.,
            angles: ParameterRange { min: PI, max: 3. * FRAC_PI_2 },
        })
        .unwrap();
        s.execute(join(false)).unwrap();
        let KernelEntityV2::Curve { curve: Curve3D::Arc { radius, angles, .. }, .. } =
            s.entity(&id("joined")).unwrap()
        else {
            panic!("antiparallel normals cannot turn a same-circle run into a NURBS")
        };
        assert_eq!((*radius, angles.min, angles.max), (2., 0., PI));
    }

    #[test]
    fn arc_plane_predicate_distinguishes_exact_cancellation_from_rounded_zero() {
        let e = f64::EPSILON;
        let a = Vec3::new(1. + e, 1., 0.);
        let b = Vec3::new(1., 1. - e, 0.);
        // Binary64 (1+e)*(1-e) rounds to one, but the exact determinant is -e².
        assert!(!parallel_arc_normals(a, b).unwrap());
        assert!(parallel_arc_normals(a, a * -0.25).unwrap());
    }
}
