//! Resolve a pointer choice in the supplied construction plane. Cursor math
//! chooses an interval, endpoint or side only: no sampled coordinate is ever
//! used as a Trim/Extend intersection or as a fitted output control point.
use super::*;
#[path = "round_plane_depth.rs"]
mod round_plane_depth;
#[path = "round_closed_offset.rs"]
mod round_closed_offset;
#[path = "offset_curve_cap.rs"]
mod cap;
#[path = "session_curve_pick_graph.rs"]
mod graph;

type P = [f64; 2];

fn finite(p: P) -> Result<()> {
    if p.into_iter().all(f64::is_finite) {
        Ok(())
    } else {
        Err(invalid("nonfinite chart pick"))
    }
}
fn delta(b: P, a: P) -> P {
    [b[0] - a[0], b[1] - a[1]]
}
fn length(v: P) -> f64 {
    v[0].hypot(v[1])
}
fn projected(start: P, end: P, pick: P) -> Result<(f64, f64, f64)> {
    let v = delta(end, start);
    let len = length(v);
    let u = [v[0] / len, v[1] / len];
    let q = delta(pick, start);
    let along = q[0] * u[0] + q[1] * u[1];
    let side = u[0] * q[1] - u[1] * q[0];
    let t = along / len;
    let dist = length([along - along.clamp(0., len), side]);
    if !len.is_finite() || len <= 0. || !t.is_finite() || !side.is_finite() || !dist.is_finite() {
        return Err(invalid("cannot resolve finite source projection"));
    }
    Ok((t, side, dist))
}
fn angle(center: P, pick: P) -> Result<f64> {
    let d = delta(pick, center);
    if d == [0., 0.] || !d.iter().all(|v| v.is_finite()) {
        return Err(invalid("circular pick has no unique direction"));
    }
    Ok(d[1].atan2(d[0]).rem_euclid(TAU))
}
fn pick_parameter(c: Curve2D, pick: P) -> Result<f64> {
    match c {
        Curve2D::Line { start, end } => Ok(projected(start, end, pick)?.0),
        Curve2D::Arc { center, .. } | Curve2D::Circle { center, .. } => angle(center, pick),
    }
}
/// Exact side of a native directed line in the certified chart; no normalized direction or cutoff.
fn directed_side(start: P, end: P, pick: P) -> Result<i8> {
    use crate::brep::v2::projection::Dyadic as D;
    finite(pick)?;
    let d = D::from_f64;
    let x = d(start[0])?;
    let y = d(start[1])?;
    let dx = d(end[0])?.sub(x)?;
    let dy = d(end[1])?.sub(y)?;
    let qx = d(pick[0])?.sub(x)?;
    let qy = d(pick[1])?.sub(y)?;
    Ok(dx.mul(qy)?.sub(dy.mul(qx)?)?.significand.signum() as i8)
}
fn conic_pick(frame: KernelLocalPlaneV2, source: &Plane, pick: P) -> Result<(f64, RigidPlacement, P, f64)> {
    let sense = conic_sense(frame, source)?;
    let plane = rigid_plane(frame)?;
    let center = plane.local_point(source.origin).map_err(|_| invalid("unrepresentable circular pick"))?;
    let q = delta(pick, [center.x, center.y]);
    let radial = length(q);
    if !radial.is_finite() {
        return Err(invalid("nonfinite circular pick"));
    }
    Ok((sense, plane, q, radial))
}

fn conic_side(sense: f64, radius: f64, radial: f64) -> i8 {
    let difference = (radius - radial) * sense;
    if difference.abs() <= GEOMETRY_TOLERANCE { 0 } else { difference.signum() as i8 }
}

impl KernelSessionV2 {
    fn native_offset_side(&self, source: &EntityIdV2, frame: KernelLocalPlaneV2, pick: P) -> Result<i8> {
        match self.entity(source) {
            Some(KernelEntityV2::Curve { curve: Curve3D::Line { start, end }, .. }) => {
                let chart = UnaryChart::for_line(frame, *start, *end)?;
                directed_side(chart.project(*start)?, chart.project(*end)?, chart.pick(pick))
            }
            Some(KernelEntityV2::Curve {
                curve: Curve3D::Circle { frame: source_frame, radius }
                    | Curve3D::Arc { frame: source_frame, radius, .. }, ..
            }) => {
                let (sense, _, _, radial) = conic_pick(frame, source_frame, pick)?;
                Ok(conic_side(sense, *radius, radial))
            }
            Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. })
                if curve.degree == 1 =>
            {
                let (_, points, pick) = polyline_offset_chart(curve, frame, pick, PolylineOffsetPlane::Source)?;
                for p in points.windows(2) {
                    if projected(p[0], p[1], pick)?.2 <= GEOMETRY_TOLERANCE {
                        return Ok(0);
                    }
                }
                Ok(signed_side(&polyline_rails(&points), pick)? as i8)
            }
            _ => Err(unsupported("offset side certificate requires a native line, arc, circle or line chain")),
        }
    }
    pub(in crate::brep::v2::session) fn freeze_offset_side(&self, cmd: &KernelCommandV2) -> Option<OffsetPairSideWitness> {
        let KernelCommandV2::CurveEdit { edits } = cmd else { return None };
        let [KernelCurveEditV2::OffsetPicked { curve, chart, pick, distance: Some(d), both_sides: true, .. }] =
            edits.as_slice() else { return None };
        if !d.is_finite() || *d <= 0. { return None; }
        let sign = self.native_offset_side(curve, *chart, *pick).ok()?;
        (sign != 0).then(|| OffsetPairSideWitness { source: curve.clone(), chart: *chart, sign })
    }

    /// Read-only; CAS lease matching rejects cancelled/replaced, foreign or stale generations.
    pub fn query_offset_preview_side(&self, lease: &PreviewLeaseV2, source: &EntityIdV2, pick: P) -> Result<OffsetPreviewSideV2> {
        use OffsetPreviewSideV2::*;
        let Some(cert) = &self.match_preview(lease)?.offset_side else { return Ok(Unknown); };
        if &cert.source != source { return Ok(Unknown); }
        Ok(match self.native_offset_side(source, cert.chart, pick) {
            Ok(0) => Zero,
            Ok(s) if s == cert.sign => Same,
            Ok(_) => Opposite,
            Err(_) => Unknown,
        })
    }
}
fn signed_side(curves: &[Curve2D], pick: P) -> Result<f64> {
    if let [Curve2D::Line { start, end }] = curves {
        return match directed_side(*start, *end, pick)? {
            1 => Ok(1.),
            -1 => Ok(-1.),
            _ => Err(invalid("side pick lies on source")),
        };
    }
    let mut best: Option<(f64, f64)> = None;
    let mut ambiguous = false;
    for &c in curves {
        let (dist, side) = match c {
            Curve2D::Line { start, end } => {
                let (_, s, d) = projected(start, end, pick)?;
                (d, s)
            }
            Curve2D::Arc {
                center,
                radius,
                sense,
                ..
            }
            | Curve2D::Circle {
                center,
                radius,
                sense,
            } => {
                let radial = radius - length(delta(pick, center));
                (
                    radial.abs(),
                    if sense == CurveSense2D::Forward {
                        radial
                    } else {
                        -radial
                    },
                )
            }
        };
        if !dist.is_finite() || !side.is_finite() {
            return Err(invalid("nonfinite offset side"));
        }
        match best {
            Some((d, s)) if dist == d => {
                ambiguous |= s.signum() != side.signum() || side == 0.;
            }
            Some((d, _)) if dist > d => (),
            _ => {
                best = Some((dist, side));
                ambiguous = false;
            }
        }
    }
    match best {
        Some((_, s)) if !ambiguous && s != 0. => Ok(s.signum()),
        _ => Err(invalid(
            "side pick lies on source or has conflicting nearest sides",
        )),
    }
}
// Check actual nonadjacent support contacts; arcs crossing the phase seam
// are split only for the event solver, never tessellated.
fn simple_rounded_rails(parts:&[Curve2D],closed:bool)->Result<()> {
    use crate::brep::v2::curve_2d::curve_events::{intersect_curves,PairEvents};
    let finite=|curve| match curve {
        Curve2D::Arc{center,radius,min,max,sense} if max>TAU => vec![
            Curve2D::Arc{center,radius,min,max:TAU,sense},
            Curve2D::Arc{center,radius,min:0.,max:max-TAU,sense},
        ],
        _=>vec![curve],
    };
    let boxes=closed.then(||parts.iter().copied().map(cap::bounds).collect::<Vec<_>>());
    for (i,&a) in parts.iter().enumerate() {
        for (j,&b) in parts.iter().enumerate().skip(i+2) {
            if closed && i==0 && j+1==parts.len() {continue;}
            if let Some(b)=&boxes {
                if (0..2).any(|k|b[i][1][k]<b[j][0][k]||b[j][1][k]<b[i][0][k]) {continue;}
            }
            for a in finite(a) {for b in finite(b) {
                let overlap=match intersect_curves(a,b)? {
                    PairEvents::Points(hits)=>!hits.is_empty(),
                    PairEvents::SharedSupport=>match (a,b) {
                        (Curve2D::Line{start:p,end:q},Curve2D::Line{start:r,end:s})=>{
                            let k=usize::from((p[1]-q[1]).abs()>(p[0]-q[0]).abs());
                            p[k].min(q[k]).max(r[k].min(s[k]))<=p[k].max(q[k]).min(r[k].max(s[k]))
                        }
                        (Curve2D::Arc{min:a,max:b,..},Curve2D::Arc{min:c,max:d,..})=>
                            a.max(c)<=b.min(d) || (a==0.&&d==TAU) || (c==0.&&b==TAU),
                        _=>true,
                    },
                };
                if overlap {return Err(unsupported("nonadjacent offset spans intersect or touch"));}
            }}
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum PolylineOffsetPlane {
    LegacyConstruction,
    Source,
}

// Use the construction plane axes as a rigid chart, not an axis gate.
fn polyline_offset_chart(
    curve: &NurbsCurve, frame: KernelLocalPlaneV2, pick: P, mode: PolylineOffsetPlane,
) -> Result<(RigidPlacement, Vec<P>, P)> {
    // For degree one, each nonempty knot interval has its own two
    // controlling poles, regardless of their positive rational weights.
    // Empty end intervals do not create rails; a full break cannot be
    // bridged by inventing a segment between disconnected poles.
    let mut vertices=Vec::new();
    for (i,poles) in curve.control_points.windows(2).enumerate() {
        if curve.knots[i+1]>=curve.knots[i+2] {continue;}
        let (a,b)=(poles[0].pos,poles[1].pos);
        if let Some(last)=vertices.last() {
            if *last!=a {return Err(unsupported("offset rails must form one connected native curve"));}
        } else {
            vertices.push(a);
        }
        if a!=b {vertices.push(b);}
    }
    if curve.closed {vertices=round_closed_offset::coalesce_straight_closed(vertices);}
    let Some(&anchor)=vertices.first().filter(|_|vertices.len()>=2) else {
        return Err(invalid("offset needs a nonzero source rail"));
    };
    let input=rigid_plane(frame)?;
    let mut local_frame=input.frame();
    local_frame.origin = match mode {
        PolylineOffsetPlane::LegacyConstruction => {
            // Previously accepted Round and Cap commands must replay their
            // exact original geometry in archived mixed document history.
            let depth = round_plane_depth::point_plane_depth(
                xyz(anchor), xyz(local_frame.origin), xyz(local_frame.normal),
            ).ok_or_else(|| unsupported("offset source-to-plane depth is not representable"))?;
            if depth.abs() > GEOMETRY_TOLERANCE {
                return Err(unsupported("offset rails must share the construction plane"));
            }
            anchor - local_frame.normal * depth
        }
        // The supplied construction plane fixes direction, not source height.
        PolylineOffsetPlane::Source => anchor,
    };
    let plane=RigidPlacement::try_from(local_frame).map_err(BrepV2Error::from)?;
    // Shift the pick expressed in the old CPlane without reconstructing
    // a large world point or subtracting a metre-scale offset from its origin.
    let shift=input.local_point(local_frame.origin).map_err(BrepV2Error::from)?;
    let pick=delta(pick,[shift.x,shift.y]);
    let points=vertices.into_iter().map(|p| {
        let q=plane.local_point(p).map_err(BrepV2Error::from)?;
        match mode {
            PolylineOffsetPlane::LegacyConstruction => {
                if q.z.abs()>GEOMETRY_TOLERANCE {
                    return Err(unsupported("offset rails must share the construction plane"));
                }
            }
            PolylineOffsetPlane::Source => {
                let depth=round_plane_depth::point_plane_depth(
                    xyz(p),xyz(anchor),xyz(local_frame.normal),
                ).ok_or_else(|| unsupported("offset source-to-plane depth is not representable"))?;
                if depth.abs()>GEOMETRY_TOLERANCE {
                    return Err(unsupported("offset rails must share a plane parallel to the construction plane"));
                }
            }
        }
        Ok([q.x,q.y])
    }).collect::<Result<Vec<_>>>()?;
    Ok((plane,points,pick))
}

struct ThroughProjection {
    along: f64,
    remaining: f64,
    start_error: f64,
    end_error: f64,
    side: f64,
    side_error: f64,
    exact_side: Option<bool>,
    distance: f64,
    error: f64,
}

fn picked_signed_width(start:P,end:P,pick:P,length:f64) -> Option<(f64,bool)> {
    use crate::brep::v2::projection::Dyadic as D;
    // Compute the determinant before normalizing the direction. In
    // particular, a tiny exact side of a long diagonal is not uncertain
    // merely because each of the two products has a large magnitude.
    let difference = |a:f64,b:f64|D::from_f64(a).ok()?.sub(D::from_f64(b).ok()?).ok();
    let x=difference(end[0],start[0])?;
    let y=difference(end[1],start[1])?;
    let qx=difference(pick[0],start[0])?;
    let qy=difference(pick[1],start[1])?;
    let det=x.mul(qy).ok()?.sub(y.mul(qx).ok()?).ok()?;
    if det.significand==0 {return Some((0.,false));}
    let bits=length.to_bits();
    let biased=(bits>>52) as i32;
    let length_exponent=if biased==0 {-1011-bits.leading_zeros() as i32} else {biased-1023};
    let power=|e:i32|f64::from_bits(if e< -1022 {1 << (e+1074)} else {((e+1023) as u64)<<52});
    let mut width=(det.significand as f64)/(length/power(length_exponent));
    let mut exponent=det.exponent()-length_exponent;
    // Exponent staging keeps an otherwise finite ratio from underflowing
    // or overflowing merely while expressing the unnormalized determinant.
    while exponent.abs()>512 {
        let step=exponent.signum()*512;
        width*=power(step);
        exponent-=step;
    }
    Some((width*power(exponent),true))
}

fn through_projection(start: P, end: P, pick: P) -> Result<ThroughProjection> {
    use crate::brep::v2::deterministic_curve_angles::radial_distance;
    let [x,y] = delta(end,start);
    let length = radial_distance(x,y);
    if !(length > 0. && length.is_finite()) {
        return Err(invalid("through-point offset needs a finite nonzero rail"));
    }
    let [qx,qy] = delta(pick,start);
    let [ex,ey] = delta(end,pick);
    let [ux,uy] = [x/length,y/length];
    let along = ux.mul_add(qx,uy*qy);
    let remaining = ux.mul_add(ex,uy*ey);
    let uyqx = uy*qx;
    let compensated = ux.mul_add(qy,-uyqx) + (-uy).mul_add(qx,uyqx);
    let signed = picked_signed_width(start,end,pick,length);
    let side = signed.map_or(compensated,|(width,_)|width);
    if !along.is_finite() || !remaining.is_finite() || !side.is_finite() {
        return Err(unsupported("through-point projection exceeds model precision"));
    }
    // Independent endpoint signs: subtracting a station from the entire
    // span can erase a representable foot close to either endpoint.
    let uncertainty = |a:f64,b:f64| (32.*f64::EPSILON)*a.abs()+(32.*f64::EPSILON)*b.abs();
    let start_error = uncertainty(ux*qx,uy*qy);
    let end_error = uncertainty(ux*ex,uy*ey);
    let outside = 0.0_f64.max(-along).max(-remaining);
    let distance = radial_distance(outside,side);
    let station_error = if outside==0. { 0. } else if along<remaining {start_error} else {end_error};
    // Arithmetic uncertainty for nearest-distance comparison, not a model
    // tolerance or a station cutoff measured against the whole rail length.
    let side_error = if signed.is_some() {uncertainty(side,0.)} else {uncertainty(ux*qy,uyqx)};
    let error = station_error + side_error + uncertainty(distance,0.);
    if !distance.is_finite() {
        return Err(unsupported("through-point distance exceeds model precision"));
    }
    Ok(ThroughProjection {along,remaining,start_error,end_error,side,side_error,exact_side:signed.map(|(_,nonzero)|nonzero),distance,error})
}

fn polyline_through_offset(
    plane: RigidPlacement, points: &[P], pick: P, corner: OffsetCorner2D, closed: bool,
) -> Result<Curve3D> {
    let projections = points.windows(2).map(|p|through_projection(p[0],p[1],pick))
        .collect::<Result<Vec<_>>>()?;
    let (index,near) = projections.iter().enumerate()
        .min_by(|(_,a),(_,b)|a.distance.total_cmp(&b.distance))
        .ok_or_else(||invalid("missing through-point support"))?;
    if projections.iter().enumerate().any(|(i,p)|i!=index && p.distance-near.distance<=p.error+near.error) ||
        near.along<=near.start_error || near.remaining<=near.end_error
    {
        return Err(invalid("nearest through-point support is tied or a source corner"));
    }
    if near.exact_side==Some(false) {return Err(invalid("side pick lies on source"));}
    if near.side.abs()<=near.side_error {
        return Err(unsupported("through-point side is numerically unresolved"));
    }
    let parts = offset_polyline_parts_at(points,near.side,corner,closed)?;
    // Both native polyline builders emit exactly one line per source rail in
    // traversal order, with optional analytic arcs between them. Certify the
    // retained part of the chosen rail, not any convenient adjacent result.
    let Some((part_index,_)) = parts.iter().enumerate()
        .filter(|(_,c)|matches!(c,Curve2D::Line {..})).nth(index)
    else { return Err(invalid("missing through-point offset rail")); };
    // Match boundary's native segment layout: each rail contributes one
    // clamped span, an analytic arc contributes one span per quadrant.
    // Certify the emitted controls, including any assembled seam weld.
    let span:usize=parts[..part_index].iter().map(|c|match *c {
        Curve2D::Arc {min,max,..}=>((max-min).abs()/std::f64::consts::FRAC_PI_2).ceil() as usize,
        _=>1,
    }).sum();
    let boundary=super::curve_regions::boundary(plane,parts,closed)?;
    let Curve3D::NurbsCurve {curve}=&boundary else {
        return Err(invalid("missing native through-point boundary"));
    };
    let start=span*curve.degree;
    let actual=curve.control_points.get(start..=start+curve.degree)
        .ok_or_else(||invalid("missing retained through-point span"))?;
    let local = |i:usize| -> Result<Vec3> {
        plane.local_point(actual[i].pos).map_err(|error|BrepV2Error::from(error).into())
    };
    let a=local(0)?;
    let b=local(curve.degree)?;
    let proof=through_projection([a.x,a.y],[b.x,b.y],pick)?;
    if proof.along<0. || proof.remaining<0. {
        return Err(invalid("through point removed by certified corner trim"));
    }
    let t=proof.along/(proof.along+proof.remaining);
    let residual=if curve.degree==1 {
        // Verify perpendicular residual directly on the stored line. A
        // rounded world-coordinate interpolation can invent a micrometre
        // miss even when the represented endpoints contain the exact pick.
        (proof.side.abs()+proof.side_error).hypot((b.z-a.z).mul_add(t,a.z))
    } else {
        let mid=local(1)?;
        let on=a.lerp(mid,t).lerp(mid.lerp(b,t),t);
        distance(on,Vec3::new(pick[0],pick[1],0.))?
    };
    if residual>GEOMETRY_TOLERANCE {
        return Err(unsupported("retained through-point span exceeds model precision"));
    }
    Ok(boundary)
}

fn picked_polyline_offset(
    curve: &NurbsCurve, frame: KernelLocalPlaneV2, pick: P, offset: Option<f64>, corner: OffsetCorner2D,
) -> Result<Curve3D> {
    let build = |mode| {
        let (plane,points,pick)=polyline_offset_chart(curve,frame,pick,mode)?;
        let rails=polyline_rails(&points);
        if let Some(offset)=offset {
            return offset_polyline_at(plane,&points,offset*signed_side(&rails,pick)?,corner,curve.closed);
        }
        // Replay previously accepted exact geometry unchanged. A dyadic
        // representability failure is not a geometric obstruction.
        match offset_chain_through_point_2d(&rails,curve.closed,pick,corner) {
            Ok(parts)=>{
                // The exact geometry helper allows zero distance. A picked
                // offset still needs a nonzero side, including on source planes
                // parallel to (but displaced from) the construction plane.
                signed_side(&rails,pick)?;
                super::curve_regions::boundary(plane,parts,curve.closed)
            },
            Err(BrepV2Error::UnsupportedGeometry {..})=>polyline_through_offset(plane,&points,pick,corner,curve.closed),
            Err(error)=>Err(error.into()),
        }
    };
    if offset.is_some() && corner == OffsetCorner2D::Round {
        if let Ok(legacy) = build(PolylineOffsetPlane::LegacyConstruction) {
            return Ok(legacy);
        }
    }
    build(PolylineOffsetPlane::Source)
}

fn polyline_rails(points: &[P]) -> Vec<Curve2D> {
    points.windows(2).map(|p| Curve2D::Line { start: p[0], end: p[1] }).collect()
}

fn offset_polyline_at(
    plane: RigidPlacement, points: &[P], d: f64, corner: OffsetCorner2D, closed: bool,
) -> Result<Curve3D> {
    super::curve_regions::boundary(plane,offset_polyline_parts_at(points,d,corner,closed)?,closed)
}

fn offset_polyline_parts_at(points: &[P], d: f64, corner: OffsetCorner2D, closed: bool) -> Result<Vec<Curve2D>> {
    if closed && corner == OffsetCorner2D::Round {
        use round_closed_offset::ClosedRoundError::*;
        round_closed_offset::closed_round_parts(points,d,GEOMETRY_TOLERANCE)
            .map_err(|e| match e {
                InvalidRing=>invalid("closed offset needs a nonreversing native line loop"),
                ConsumedRail=>invalid("offset consumes a source rail"),
                IntersectingRails=>unsupported("nonadjacent offset spans intersect or touch"),
                Unrepresentable=>unsupported("closed offset is not representable at model precision"),
            })
    } else {
        offset_polyline_parts(points,d,corner,closed)
    }
}

fn open_offset_parts(points:&[P],d:f64,corner:OffsetCorner2D)->Result<Vec<Curve2D>> {
    offset_polyline_parts(points,d,corner,false)
}

fn offset_polyline_parts(points:&[P],d:f64,corner:OffsetCorner2D,closed:bool)->Result<Vec<Curve2D>> {
    use crate::brep::v2::deterministic_curve_angles as trig;
    let rail=|start,end|Curve2D::Line{start,end};
    if closed && (points.len()<4 || points.first()!=points.last()) {
        return Err(invalid("closed offset requires a continuous line ring"));
    }
    let source=polyline_rails(points);
    simple_rounded_rails(&source,closed)?;
    let dot=|[x,y]:P,[u,v]:P|x.mul_add(u,y*v);
    let cross=|[x,y]:P,[u,v]:P| {
        let yu=y*u;
        x.mul_add(v,-yu)+(-y).mul_add(u,yu)
    };
    let mul=|[x,y]:P,s:f64|[x*s,y*s];
    let add=|[x,y]:P,[u,v]:P|[x+u,y+v];
    let verify=|p:P,origin:P,tangent:P| -> Result<()> {
        if (cross(tangent,delta(p,origin))-d).abs()>GEOMETRY_TOLERANCE {
            return Err(unsupported("offset rail is not representable at model precision"));
        }
        Ok(())
    };
    let mut directions=Vec::with_capacity(source.len());
    let mut shifted=Vec::with_capacity(source.len());
    for p in points.windows(2) {
        let raw=delta(p[1],p[0]);
        let length=trig::radial_distance(raw[0],raw[1]);
        if !(length>0.) {return Err(invalid("offset needs nonzero source rails"));}
        let u=mul(raw,length.recip());
        let n=mul([-u[1],u[0]],d);
        let [a,b]=[add(p[0],n),add(p[1],n)];
        if a==p[0] || b==p[1] {return Err(unsupported("offset displacement is not representable"));}
        verify(a,p[0],u)?;verify(b,p[1],u)?;
        directions.push((raw,u,n));
        shifted.push([a,b]);
    }
    let mut arcs=vec![None;shifted.len()];
    for i in 0..if closed { shifted.len() } else { shifted.len()-1 } {
        let j=(i+1)%shifted.len();
        let (u0,u,du)=directions[i];
        let (v0,v,dv)=directions[j];
        let (sign,sin,cos)=(cross(u0,v0).signum(),cross(u,v).abs(),dot(u,v));
        let center=points[i+1];
        if sin==0. {
            if cos<=0. {return Err(invalid("reversing rails have no simple offset corner"));}
            let seam=shifted[i][1];
            verify(seam,center,v)?;
            shifted[j][0]=seam;
        } else if sign*d>0. || corner==OffsetCorner2D::Sharp {
            // Inner rails trim toward each other; a sharp outer corner
            // extends to the same finite miter from the opposite side.
            let half_tan=if cos>=0. {sin/(1.+cos)} else {(1.-cos)/sin};
            let signed=if sign*d>0. {-d.abs()} else {d.abs()};
            let seam=add(shifted[i][1],mul(u,signed*half_tan));
            verify(seam,center,u)?;verify(seam,center,v)?;
            shifted[i][1]=seam;
            shifted[j][0]=seam;
        } else {
            let (dir,sense)=if sign>0. {(du,CurveSense2D::Forward)} else {(dv,CurveSense2D::Reversed)};
            let phase=trig::bearing(dir[0],dir[1]).rem_euclid(TAU);
            let from=if phase==TAU {0.} else {phase};
            let to=from+trig::bearing(cos,sin);
            if !(to>from) {return Err(unsupported("offset arc sweep is not representable"));}
            arcs[i]=Some(Curve2D::Arc{center,radius:d.abs(),min:from,max:to,sense});
        }
    }
    let mut parts=Vec::new();
    for (([a,b],(_,u,_)),arc) in shifted.into_iter().zip(directions).zip(arcs) {
        if !(dot(u,delta(b,a))>0.) {return Err(invalid("offset consumes a source rail"));}
        parts.push(rail(a,b));
        parts.extend(arc);
    }
    simple_rounded_rails(&parts,closed)?;
    Ok(parts)
}

fn capped_offset(source:&Curve3D,frame:KernelLocalPlaneV2,pick:P,distance:Option<f64>,
    corner:OffsetCorner2D,kind:KernelOffsetCapV2)
    ->Result<Curve3D>
{
    let kind=match kind {KernelOffsetCapV2::Flat=>cap::Cap::Flat,KernelOffsetCapV2::Round=>cap::Cap::Round};
    let error=|e|match e {
        cap::CapError::InvalidRail=>invalid("cap offset has a collapsed source or inner rail"),
        cap::CapError::Unrepresentable=>unsupported("offset cap exceeds model precision"),
    };
    let (plane,parts)=match *source {
        Curve3D::Line {start,end}=>{
            let chart=UnaryChart::for_line(frame,start,end)?;
            let (a,b)=(chart.project(start)?,chart.project(end)?);
            let d=if let Some(d)=distance {d} else {
                let (t,d,_)=projected(a,b,chart.pick(pick))?;
                if !(0. ..=1.).contains(&t) || d==0. {
                    return Err(invalid("through point must offset the finite source rail"));
                }
                d.abs()
            };
            // The two rails and endpoint half-disks of a segment are
            // disjoint by construction, even when the radius is long.
            let parts=cap::line_cap(a,b,d,kind,GEOMETRY_TOLERANCE).map_err(error)?;
            return super::curve_regions::boundary(chart.placement,parts.into(),true);
        }
        Curve3D::Arc {frame:original,radius,angles}=>{
            let d=if let Some(d)=distance {d} else {
                let (_,plane,q,radial)=conic_pick(frame,&original,pick)?;
                check_arc_through_pick(plane,original,angles,radius,q)?;
                (radial-radius).abs()
            };
            if d==0. {return Err(invalid("through point lies on the arc"));}
            let plane=RigidPlacement::try_from(original).map_err(BrepV2Error::from)?;
            (plane,cap::arc_cap(radius,angles.min,angles.max,d,kind,GEOMETRY_TOLERANCE).map_err(error)?.to_vec())
        }
        Curve3D::NurbsCurve {ref curve} if curve.degree==1 && !curve.closed=>{
            let (plane,points,pick)=polyline_offset_chart(curve,frame,pick,PolylineOffsetPlane::LegacyConstruction)?;
            let d=match distance {
                Some(d)=>d,
                None=>{
                    let mut closest=f64::INFINITY;
                    for span in points.windows(2) {
                        let (t,side,_)=projected(span[0],span[1],pick)?;
                        if (0. ..=1.).contains(&t) {closest=closest.min(side.abs());}
                    }
                    if !closest.is_finite()||closest==0. {
                        return Err(invalid("through point must offset a finite source rail"));
                    }
                    closest
                }
            };
            let mut left=open_offset_parts(&points,d,corner)?;
            let right=open_offset_parts(&points,-d,corner)?;
            let ends=|parts:&[Curve2D]|{
                // Open profile offsets always start and end on the
                // endpoint rails; only internal corners insert arcs.
                let Curve2D::Line {start,..}=parts[0] else{unreachable!()};
                let Curve2D::Line {end,..}=parts[parts.len()-1] else{unreachable!()};
                [start,end]
            };
            let [l0,l1]=ends(&left);
            let [r0,r1]=ends(&right);
            left.push(cap::end_cap(points[points.len()-1],l1,r1,d,kind,GEOMETRY_TOLERANCE).map_err(error)?);
            left.extend(right.into_iter().rev().map(Curve2D::reversed));
            left.push(cap::end_cap(points[0],r0,l0,d,kind,GEOMETRY_TOLERANCE).map_err(error)?);
            (plane,left)
        }
        _=>return Err(unsupported("end caps need an open native line, circular arc or linear polyline")),
    };
    simple_rounded_rails(&parts,true)?;
    super::curve_regions::boundary(plane,parts,true)
}

fn check_arc_through_pick(plane:RigidPlacement,source:Plane,angles:crate::brep::v2::ParameterRange,radius:f64,q:P)
    ->Result<()>
{
    let chart=plane.frame();
    let v=chart.x_axis*q[0]+chart.y_axis*q[1];
    let x=v.dot(source.x_axis);
    let y=v.dot(source.y_axis);
    let (sin,cos)=angles.min.sin_cos();
    let phase=(y*cos-x*sin).atan2(x*cos+y*sin);
    let angular_tol=GEOMETRY_TOLERANCE/radius;
    if phase.abs()>angular_tol && phase.rem_euclid(TAU)>angles.max-angles.min+angular_tol {
        return Err(invalid("through-point outside authored arc interval"));
    }
    Ok(())
}

impl Staged<'_> {
    fn primitive_pick_source(&self, id: &EntityIdV2, chart: &Chart) -> Result<Curve2D> {
        match chart.planar(self.source(id)?)? {
            ExactCurve2D::Primitive(p) => Ok(p),
            _ => Err(unsupported(
                "pick editing requires a certified line, arc or circle",
            )),
        }
    }
    pub(super) fn trim_picked(
        &mut self,
        id: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        frame: KernelLocalPlaneV2,
        picks: Vec<P>,
        world_picks: Vec<Vec3>,
        prefix: EntityIdV2,
    ) -> Result<()> {
        if cutters.contains(&id) {
            return Err(invalid("target cannot be a cutter"));
        }
        if picks.len() > LIMIT {
            return Err(invalid("expected at most 256 trim picks"));
        }
        if !world_picks.is_empty() && world_picks.len() != picks.len() {
            return Err(invalid("expected one world point per trim pick"));
        }
        valid_id(&prefix.0, "trim output prefix")?;
        use super::super::replacement::{ordinary_closed_linear, trim_analytic, trim_closed_linear, trim_spatial_line};
        let linked = self.pick_row(&id)?.cloned();
        for cutter in &cutters {
            self.pick_row(cutter)?;
        }
        let source = self.source(&id)?;
        let closed_linear = ordinary_closed_linear(source);
        let (outputs, keep_id) = match self.trim_charted(&id, &cutters, frame, &picks, &world_picks) {
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
                if closed_linear.is_some()
                    || matches!(source, Curve3D::Arc { .. } | Curve3D::Circle { .. })
                    || matches!(source, Curve3D::Line { .. }) && Chart::new(frame).and_then(|chart| {
                        self.primitive_pick_source(&id, &chart)?;
                        self.chain(&cutters, &chart)
                    }).is_err()
                    || matches!(source, Curve3D::NurbsCurve { curve } if curve.degree > 1 && !world_picks.is_empty()) =>
            {
                if !(1..=LIMIT).contains(&cutters.len()) || cutters.iter().collect::<BTreeSet<_>>().len() != cutters.len() {
                    return Err(invalid("expected a nonempty list of distinct cutters"));
                }
                let knives = cutters.iter().map(|c| self.source(c)).collect::<Result<Vec<_>>>()?;
                if let Some(polyline) = closed_linear {
                    (trim_closed_linear(polyline, &knives, frame, &picks, &world_picks)?, true)
                } else if matches!(source, Curve3D::Line { .. }) {
                    (trim_spatial_line(source, &knives, frame, &picks, &world_picks)?, false)
                } else if let Curve3D::NurbsCurve { curve } = source {
                    (super::super::session_exact_replace::trim_nurbs_with_lines(curve, &knives, &world_picks)?, false)
                } else {
                    (trim_analytic(source, &knives, frame, &picks, &world_picks)?, false)
                }
            }
            other => (other?, false),
        };
        let mut outputs = outputs.into_iter();
        if linked.is_some() && (!keep_id || outputs.len() == 0) {
            let src = self.retire_linked_pick(&id)?;
            for (i, part) in outputs.enumerate() {
                let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
                self.create(out.clone(), part)?;
                self.add_linked_pick(&src, out, true)?;
            }
            return Ok(());
        }
        let Some(first) = outputs.next() else {
            self.claim(&id)?;
            let before = self
                .session
                .entities
                .get(&id)
                .cloned()
                .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
            self.records.push(RecordDelta {
                id,
                before: Some(before),
                after: None,
            });
            return Ok(());
        };
        self.replace(id, first)?;
        for (i, part) in outputs.enumerate() {
            let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
            self.create(out.clone(), part)?;
            if let Some(src) = &linked {
                self.add_linked_pick(src, out, true)?;
            }
        }
        Ok(())
    }

    fn trim_charted(
        &self,
        id: &EntityIdV2,
        cutters: &[EntityIdV2],
        frame: KernelLocalPlaneV2,
        picks: &[P],
        world_picks: &[Vec3],
    ) -> Result<Vec<Curve3D>> {
        let chart = Chart::new(frame)?;
        let c = self.primitive_pick_source(id, &chart)?;
        let split = split_by_cutters_2d(&c.into(), &self.chain(cutters, &chart)?)?;
        let projected;
        let picks = if world_picks.is_empty() {
            picks
        } else {
            let placement = rigid_plane(frame)?;
            projected = world_picks.iter().map(|p| {
                let p = placement.local_point(*p).map_err(BrepV2Error::from)?;
                Ok([p.x, p.y])
            }).collect::<Result<Vec<_>>>()?;
            &projected
        };
        let mut discarded = BTreeSet::new();
        for &p in picks {
            finite(p)?;
            let t = pick_parameter(c, p)?;
            // Reject cursor choices numerically indistinguishable from a
            // split node; no cursor coordinate alters the analytic result.
            let mut selected = None;
            for (i, part) in split.iter().enumerate() {
                let q = if matches!(c, Curve2D::Circle { .. }) && part.to > TAU && t < part.from {
                    t + TAU
                } else {
                    t
                };
                let guard =
                    8. * f64::EPSILON * q.abs().max(part.from.abs()).max(part.to.abs()).max(1.);
                if (q - part.from).abs() <= guard || (q - part.to).abs() <= guard {
                    return Err(invalid("ambiguous pick at split node"));
                }
                if part.from < q && q < part.to && selected.replace(i).is_some() {
                    return Err(invalid("ambiguous overlapping trim intervals"));
                }
            }
            discarded.insert(selected.ok_or_else(|| invalid("pick outside the trimmed source"))?);
        }
        split.into_iter()
            .enumerate()
            .filter(|(i, _)| !discarded.contains(i))
            .flat_map(|(_, part)| part.curves)
            .map(|part| chart.spatial(part.into()))
            .collect()
    }

    pub(super) fn offset_picked(
        &mut self,
        id: EntityIdV2,
        frame: KernelLocalPlaneV2,
        pick: P,
        distance: Option<f64>,
        both_sides: bool,
        corner: OffsetCorner2D,
        cap: Option<KernelOffsetCapV2>,
        prefix: EntityIdV2,
    ) -> Result<()> {
        use crate::brep::v2::curve_2d::{offset_curve_2d, offset_extensions::offset_through_point_2d};
        finite(pick)?;
        valid_id(&prefix.0, "offset output prefix")?;
        let linked = self.pick_row(&id)?.cloned();
        let source = self.source(&id)?;
        if distance.is_some_and(|d| !d.is_finite() || d <= 0.) {
            return Err(invalid("expected positive offset distance or ThroughPoint"));
        }
        let output = if let Some(cap)=cap {
            if both_sides {return Err(invalid("end caps use one closed output instead of a BothSides pair"));}
            vec![capped_offset(source,frame,pick,distance,corner,cap)?]
        } else if let Curve3D::Line { start, end } = *source {
            let chart = UnaryChart::for_line(frame, start, end)?;
            let line = chart.line(start, end)?;
            let Curve2D::Line { start, end } = line else { unreachable!("unary line solver") };
            let pick = chart.pick(pick);
            let sign = directed_side(start, end, pick)?;
            if sign == 0 { return Err(invalid("side pick lies on source")); }
            let apply = |d| chart.spatial_line(offset_curve_2d(line, d)?);
            match (both_sides, distance) {
                (true, Some(d)) => vec![apply(d)?, apply(-d)?],
                (true, None) => return Err(invalid("BothSides requires a positive fixed distance")),
                (false, Some(d)) => vec![apply(d * f64::from(sign))?],
                (false, None) => {
                    let out = if let Ok(exact) = offset_through_point_2d(line, pick) {
                        chart.spatial_line(exact)?
                    } else {
                        let (t, side, _) = projected(start, end, pick)?;
                        if !(0. ..=1.).contains(&t) {
                            return Err(invalid("through-point foot lies outside finite rail"));
                        }
                        if side.abs() <= GEOMETRY_TOLERANCE {
                            return Err(invalid("through-point offset is below model tolerance"));
                        }
                        apply(side)?
                    };
                    vec![out]
                }
            }
        } else if let Curve3D::Circle { frame: source_frame, radius }
                    | Curve3D::Arc { frame: source_frame, radius, .. } = *source {
            let (sense, plane, q, radial) = conic_pick(frame, &source_frame, pick)?;
            if conic_side(sense, radius, radial) == 0 {
                return Err(invalid("side pick lies on source"));
            }
            let at_radius = |next| {
                if next == radius { return Err(unsupported("offset radius change is not representable")); }
                conic_with_radius(source, next)
            };
            if both_sides {
                let d = distance.ok_or_else(|| invalid("BothSides requires a positive fixed distance"))?;
                // Persistent IDs are in the source's left/right order,
                // independent of which side the pointer selects.
                vec![at_radius(radius - sense * d)?, at_radius(radius + sense * d)?]
            } else {
                if distance.is_none() {
                    if let Curve3D::Arc { angles, .. } = *source {
                        check_arc_through_pick(plane,source_frame,angles,radius,q)?;
                    }
                }
                let next = distance.map_or(radial, |d| radius + d * (radial - radius).signum());
                vec![at_radius(next)?]
            }
        } else if both_sides {
            let Curve3D::NurbsCurve { curve } = source else {
                return Err(unsupported("picked BothSides requires a native line, arc, circle or line chain"));
            };
            if curve.degree != 1 {
                return Err(unsupported("picked BothSides requires a native line, arc, circle or line chain"));
            }
            let d=distance.ok_or_else(||invalid("BothSides requires a positive fixed distance"))?;
            let (plane,points,_)=polyline_offset_chart(curve,frame,pick,PolylineOffsetPlane::Source)?;
            // Compute both real offsets before creating either result.
            // The persistent IDs follow traversal left/right, not the cursor.
            vec![
                offset_polyline_at(plane,&points,d,corner,curve.closed)?,
                offset_polyline_at(plane,&points,-d,corner,curve.closed)?,
            ]
        } else {
            let legacy = || -> Result<Vec<Curve3D>> {
                let chart = Chart::new(frame)?;
                let closed = matches!(source, Curve3D::NurbsCurve { curve } if curve.closed);
                let cs = self.offset_primitives(std::slice::from_ref(&id), &chart, closed)?;
                let side = signed_side(&cs, pick)?;
                let out = match distance {
                    Some(d) => offset_chain_2d(&cs, closed, side * d, corner)?,
                    None => offset_chain_through_point_2d(&cs, closed, pick, corner)?,
                };
                Ok(vec![match out.as_slice() {
                    [only] => chart.spatial((*only).into())?,
                    _ if out.iter().any(|c| matches!(c, Curve2D::Arc { .. })) =>
                        super::curve_regions::boundary(rigid_plane(frame)?, out, closed)?,
                    _ => chart.line_chain(out.into_iter().map(Into::into).collect(), closed)?,
                }])
            };
            match legacy() {
                Ok(output) => output,
                Err(error) => match (source, distance, corner) {
                    (Curve3D::NurbsCurve {curve}, distance, corner)
                        if curve.degree==1 && (2..=LIMIT).contains(&curve.control_points.len())
                            && curve.control_points.iter().all(|p|p.weight>0.) =>
                        vec![picked_polyline_offset(curve,frame,pick,distance,corner)?],
                    _ => return Err(error),
                },
            }
        };
        for (i, curve) in output.into_iter().enumerate() {
            let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
            self.create(out.clone(), curve)?;
            if let Some(src) = &linked {
                self.add_linked_pick(src, out, false)?;
            }
        }
        Ok(())
    }
    pub(super) fn extend_picked(
        &mut self,
        id: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        frame: KernelLocalPlaneV2,
        pick: P,
        world_pick: Option<Vec3>,
    ) -> Result<()> {
        finite(pick)?;
        if cutters.contains(&id) {
            return Err(invalid("target cannot be a boundary"));
        }
        self.pick_row(&id)?;
        for boundary in &cutters {
            self.pick_row(boundary)?;
        }
        let source = self.source(&id)?;
        let out = match self.extend_charted(&id, &cutters, frame, pick, world_pick) {
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }))
                if matches!(source, Curve3D::Line { .. } | Curve3D::Arc { .. }) =>
            {
                if !(1..=LIMIT).contains(&cutters.len()) || cutters.iter().collect::<BTreeSet<_>>().len() != cutters.len() {
                    return Err(invalid("expected a nonempty list of distinct boundaries"));
                }
                let cutters = cutters.iter().map(|c| self.source(c)).collect::<Result<Vec<_>>>()?;
                super::super::replacement::extend_analytic(source, &cutters, frame, pick, world_pick)?
            }
            other => other?,
        };
        self.replace(id, out)
    }

    fn extend_charted(
        &self,
        id: &EntityIdV2,
        cutters: &[EntityIdV2],
        frame: KernelLocalPlaneV2,
        pick: P,
        world_pick: Option<Vec3>,
    ) -> Result<Curve3D> {
        let chart = Chart::new(frame)?;
        let c = self.primitive_pick_source(id, &chart)?;
        let pick = if let Some(world) = world_pick {
            let p = rigid_plane(frame)?.local_point(world).map_err(BrepV2Error::from)?;
            [p.x, p.y]
        } else {
            pick
        };
        let (start, end) = match c {
            Curve2D::Line { start, end } => (start, end),
            Curve2D::Arc {
                center,
                radius,
                min,
                max,
                sense,
            } => {
                let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                let (a, b) = (at(min), at(max));
                if sense == CurveSense2D::Forward {
                    (a, b)
                } else {
                    (b, a)
                }
            }
            _ => return Err(unsupported("a closed curve has no end to extend")),
        };
        let (a, b) = (length(delta(pick, start)), length(delta(pick, end)));
        if !a.is_finite() || !b.is_finite() || (a - b).abs() <= 8. * f64::EPSILON * a.max(b) {
            return Err(invalid("ambiguous endpoint: pick closer to one end"));
        }
        let end = if a < b {
            ExtendEnd2D::Start
        } else {
            ExtendEnd2D::End
        };
        let out = extend_to_cutters_2d(
            &c.into(),
            end,
            ExtendMode2D::Smooth,
            &self.chain(cutters, &chart)?,
        )?;
        chart.spatial(out.into())
    }
}
