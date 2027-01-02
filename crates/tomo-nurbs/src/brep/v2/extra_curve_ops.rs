//! Pure-Rust exact curve and edge authoring tools (Wave 4A).
//!
//! All emitted curves are `Curve3D::Line`, `Curve3D::Circle`, `Curve3D::Arc`,
//! or validated clamped `Curve3D::NurbsCurve` (never `Curve3D::Ellipse`).
use super::{
    command::{EdgeTargetV2, EntityIdV2},
    edit_subobject,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, ParameterRange,
};
use crate::{ops, ControlPoint, NurbsCurve};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};

#[path = "wave5_crv_seam.rs"]
mod seam;
#[path = "extra_curve_match_g2.rs"]
mod match_g2;
#[cfg(test)]
#[path = "extra_curve_match_g1_average_tests.rs"]
mod match_g1_average_tests;

const TOL: f64 = 1e-9;
const MAX_OUTPUTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveBooleanModeV2 {
    #[default]
    Union,
    Difference,
    Intersection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtraCurveOpV2 {
    /// A normalized station in native parameter space, not arc length.
    CrvSeam { source: EntityIdV2, fraction: f64 },
    /// Project a world-space curve pick onto the native curve.
    CrvSeamAtPoint { source: EntityIdV2, point: Vec3 },
    BlendCrv {
        a: EntityIdV2,
        b: EntityIdV2,
        #[serde(default)]
        g2: bool,
        #[serde(default = "default_one")]
        bulge_a: f64,
        #[serde(default = "default_one")]
        bulge_b: f64,
    },
    ArcBlend {
        a: EntityIdV2,
        b: EntityIdV2,
        #[serde(default = "default_half")]
        ratio: f64,
    },
    MatchCurve {
        source: EntityIdV2,
        target: EntityIdV2,
        /// 0 = G0 position, 1 = G1 tangent, 2 = G2 curvature.
        #[serde(default = "default_one_u8")]
        continuity: u8,
        #[serde(default)]
        average: bool,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    ConnectCurves {
        a: EntityIdV2,
        b: EntityIdV2,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    ChangeDegree {
        sources: Vec<EntityIdV2>,
        degree: usize,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    SimplifyCrv {
        sources: Vec<EntityIdV2>,
        #[serde(default = "default_simplify_tol")]
        tolerance: f64,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    #[serde(rename = "project_to_cplane")]
    ProjectToCPlane {
        sources: Vec<EntityIdV2>,
        plane: Plane,
        #[serde(default)]
        delete_input: bool,
    },
    TweenCurves {
        a: EntityIdV2,
        b: EntityIdV2,
        #[serde(default = "default_one_usize")]
        count: usize,
    },
    OffsetMultiple {
        sources: Vec<EntityIdV2>,
        distance: f64,
        /// Number of distance steps per source and per requested side.
        #[serde(default = "default_one_usize")]
        count: usize,
        #[serde(default = "default_offset_samples")]
        samples: usize,
        #[serde(default)]
        both_sides: bool,
    },
    Crv2View {
        plan: EntityIdV2,
        elevation: EntityIdV2,
        #[serde(default = "default_crv2view_samples")]
        samples: usize,
    },
    DupEdge {
        #[serde(default)]
        targets: Vec<EdgeTargetV2>,
        #[serde(default)]
        bodies: Vec<BodyId>,
    },
    DupBorder {
        bodies: Vec<BodyId>,
    },
    ReverseCurve {
        sources: Vec<EntityIdV2>,
    },
    FitCrv {
        sources: Vec<EntityIdV2>,
        #[serde(default = "default_three")]
        degree: usize,
        #[serde(default = "default_fit_tol")]
        tolerance: f64,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    FairCurve {
        sources: Vec<EntityIdV2>,
        #[serde(default = "default_fair_tol")]
        tolerance: f64,
        #[serde(default = "default_three")]
        iterations: usize,
        #[serde(default = "default_true")]
        delete_input: bool,
    },
    SubCrv {
        source: EntityIdV2,
        start_param: f64,
        end_param: f64,
    },
    CurveBoolean {
        sources: Vec<EntityIdV2>,
        #[serde(default)]
        mode: CurveBooleanModeV2,
        #[serde(default = "default_true")]
        combine_regions: bool,
        #[serde(default)]
        delete_input: bool,
    },
}

fn default_one() -> f64 { 1.0 }
fn default_half() -> f64 { 0.5 }
fn default_one_u8() -> u8 { 1 }
fn default_one_usize() -> usize { 1 }
fn default_three() -> usize { 3 }
fn default_true() -> bool { true }
fn default_simplify_tol() -> f64 { 1e-4 }
fn default_fit_tol() -> f64 { 0.01 }
fn default_fair_tol() -> f64 { 0.05 }
fn default_offset_samples() -> usize { 32 }
fn default_crv2view_samples() -> usize { 48 }

fn invalid(field: &'static str, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn finite3(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn len3(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}

fn unit_or_none(v: Vec3) -> Option<Vec3> {
    let l = len3(v);
    if l.is_finite() && l > TOL {
        Some(v * (1.0 / l))
    } else {
        None
    }
}

fn plane_from_axes(origin: Vec3, x_axis: Vec3, y_axis: Vec3) -> Plane {
    let normal = unit_or_none(x_axis.cross(y_axis)).unwrap_or(Vec3::unit_z());
    Plane { origin, x_axis, y_axis, normal }
}

fn validated_nurbs(curve: NurbsCurve) -> Result<Curve3D, BrepV2Error> {
    curve
        .validate()
        .map_err(|e| invalid("curve", e.to_string()))?;
    Ok(Curve3D::NurbsCurve { curve })
}

/// Convert any `Curve3D` into a validated clamped `NurbsCurve`.
pub fn curve3d_to_nurbs(curve: &Curve3D) -> Result<NurbsCurve, BrepV2Error> {
    match curve {
        Curve3D::Line { start, end } => {
            if !finite3(*start) || !finite3(*end) || len3(*end - *start) <= TOL {
                return Err(invalid("line", "degenerate or non-finite line"));
            }
            let c = NurbsCurve::line(*start, *end);
            c.validate().map_err(|e| invalid("line", e.to_string()))?;
            Ok(c)
        }
        Curve3D::Circle { frame, radius } => {
            if !radius.is_finite() || *radius <= TOL {
                return Err(invalid("radius", "circle radius must be positive"));
            }
            NurbsCurve::circle_on_plane(*frame, *radius)
                .map_err(|e| invalid("circle", e.to_string()))
        }
        Curve3D::Arc { frame, radius, angles } => {
            if !radius.is_finite() || *radius <= TOL {
                return Err(invalid("radius", "arc radius must be positive"));
            }
            let sweep = angles.max - angles.min;
            if !sweep.is_finite() || sweep.abs() <= TOL {
                return Err(invalid("angles", "arc sweep must be non-zero"));
            }
            NurbsCurve::arc_on_plane(
                *frame,
                *radius,
                angles.min.to_degrees(),
                angles.max.to_degrees(),
            )
            .map_err(|e| invalid("arc", e.to_string()))
        }
        Curve3D::Ellipse { frame, radius_x, radius_y } => {
            if !radius_x.is_finite() || *radius_x <= TOL || !radius_y.is_finite() || *radius_y <= TOL {
                return Err(invalid("ellipse", "ellipse radii must be positive"));
            }
            let n = 32usize;
            let pts: Vec<Vec3> = (0..n)
                .map(|i| {
                    let a = TAU * (i as f64) / (n as f64);
                    frame.origin + frame.x_axis * (radius_x * a.cos()) + frame.y_axis * (radius_y * a.sin())
                })
                .collect();
            NurbsCurve::interpolate_cubic(&pts, true)
                .map_err(|e| invalid("ellipse", e.to_string()))
        }
        Curve3D::NurbsCurve { curve } => {
            curve.validate().map_err(|e| invalid("curve", e.to_string()))?;
            Ok(curve.clone())
        }
    }
}

fn orient_pair_nearest(a: &NurbsCurve, b: &NurbsCurve) -> (NurbsCurve, NurbsCurve) {
    let a0 = a.start_point();
    let a1 = a.end_point();
    let b0 = b.start_point();
    let b1 = b.end_point();
    let d10 = len3(a1 - b0);
    let d11 = len3(a1 - b1);
    let d00 = len3(a0 - b0);
    let d01 = len3(a0 - b1);
    let best = d10.min(d11).min(d00).min(d01);
    if (best - d10).abs() <= 0.0 {
        (a.clone(), b.clone())
    } else if (best - d11).abs() <= 0.0 {
        (a.clone(), b.reverse())
    } else if (best - d00).abs() <= 0.0 {
        (a.reverse(), b.clone())
    } else {
        (a.reverse(), b.reverse())
    }
}

fn polyline_curve3d(points: &[Vec3], closed: bool) -> Result<Curve3D, BrepV2Error> {
    if points.len() < 2 {
        return Err(invalid("points", "need at least 2 points"));
    }
    if points.len() == 2 && !closed {
        if len3(points[1] - points[0]) <= TOL {
            return Err(invalid("points", "collapsed line"));
        }
        return Ok(Curve3D::Line { start: points[0], end: points[1] });
    }
    let mut pts = points.to_vec();
    if closed && pts.first() != pts.last() {
        pts.push(pts[0]);
    }
    let n = pts.len();
    let mut knots = Vec::with_capacity(n + 2);
    knots.push(0.0);
    for i in 0..n {
        knots.push(i as f64);
    }
    knots.push((n - 1) as f64);
    let cps = pts.into_iter().map(ControlPoint::unweighted).collect();
    let c = NurbsCurve::new(1, knots, cps, closed)
        .map_err(|e| invalid("polyline", e.to_string()))?;
    validated_nurbs(c)
}

/// 1. BlendCrv (G1 cubic or G2 quintic).
pub fn blend_crv(
    a: &Curve3D,
    b: &Curve3D,
    g2: bool,
    bulge_a: f64,
    bulge_b: f64,
) -> Result<Curve3D, BrepV2Error> {
    let na = curve3d_to_nurbs(a)?;
    let nb = curve3d_to_nurbs(b)?;
    let (oa, ob) = orient_pair_nearest(&na, &nb);
    let blended = ops::nurbs_blend_curves(&oa, &ob, g2, bulge_a.max(0.01), bulge_b.max(0.01))
        .map_err(|e| invalid("blend_crv", e.to_string()))?;
    validated_nurbs(blended)
}

/// Build an exact `Curve3D::Arc` passing from `p0` to `p1` with starting unit tangent `t0`.
fn arc_from_point_tangent_point(p0: Vec3, t0: Vec3, p1: Vec3) -> Result<Curve3D, BrepV2Error> {
    let chord = p1 - p0;
    let chord_len = len3(chord);
    if chord_len <= TOL {
        return Err(invalid("arc_blend", "degenerate arc chord"));
    }
    let chord_dir = chord * (1.0 / chord_len);
    let cross = t0.cross(chord_dir);
    let sin_a = len3(cross);
    if sin_a <= 1e-6 {
        return Ok(Curve3D::Line { start: p0, end: p1 });
    }
    let normal = cross * (1.0 / sin_a);
    let in_plane_n = normal.cross(t0);
    let cos_a = t0.dot(chord_dir);
    // Chord goes at angle a from t0 toward in_plane_n. Center lies on p0 + R * in_plane_n.
    let dot_n = chord.dot(in_plane_n);
    if dot_n.abs() <= 1e-9 {
        return Ok(Curve3D::Line { start: p0, end: p1 });
    }
    let radius = (0.5 * chord_len * chord_len) / dot_n;
    if !radius.is_finite() || radius.abs() > 1e6 * chord_len.max(1.0) {
        return Ok(Curve3D::Line { start: p0, end: p1 });
    }
    let r = radius.abs();
    let dir_sign = if radius >= 0.0 { 1.0 } else { -1.0 };
    let center = p0 + in_plane_n * radius;
    let x_axis = (p0 - center) * (1.0 / r);
    let y_axis = if dir_sign > 0.0 { t0 } else { -t0 };
    let frame = plane_from_axes(center, x_axis, y_axis);
    let v1 = p1 - center;
    let mut sweep = v1.dot(y_axis).atan2(v1.dot(x_axis));
    if sweep <= 0.0 {
        sweep += TAU;
    }
    if sweep > TAU - 1e-7 {
        sweep = 0.0;
    }
    if cos_a < -0.999999 && sweep > PI + 1e-4 {
        sweep = PI;
    }
    Ok(Curve3D::Arc {
        frame,
        radius: r,
        angles: ParameterRange { min: 0.0, max: sweep },
    })
}

/// 2. ArcBlend (G1 biarc connecting nearest endpoints of `a` and `b`).
pub fn arc_blend(a: &Curve3D, b: &Curve3D, ratio: f64) -> Result<Vec<Curve3D>, BrepV2Error> {
    let na = curve3d_to_nurbs(a)?;
    let nb = curve3d_to_nurbs(b)?;
    let (oa, ob) = orient_pair_nearest(&na, &nb);
    let p0 = oa.evaluate(oa.domain().1);
    let p1 = ob.evaluate(ob.domain().0);
    let t0 = unit_or_none(oa.derivative(oa.domain().1))
        .ok_or_else(|| invalid("arc_blend", "zero end tangent on curve A"))?;
    let t1 = unit_or_none(ob.derivative(ob.domain().0))
        .ok_or_else(|| invalid("arc_blend", "zero start tangent on curve B"))?;
    let chord = p1 - p0;
    let d = len3(chord);
    if d <= TOL {
        return Err(invalid("arc_blend", "endpoints already coincide"));
    }
    let ratio = if ratio.is_finite() { ratio.clamp(0.05, 0.95) } else { 0.5 };
    // Equal-tangent biarc parameter solve for mid-point junction.
    let v = t0 + t1;
    let a_coef = 2.0 * (1.0 - t0.dot(t1));
    let b_coef = 2.0 * chord.dot(v);
    let c_coef = -chord.dot(chord);
    let k = if a_coef.abs() > 1e-9 {
        let disc = (b_coef * b_coef - 4.0 * a_coef * c_coef).max(0.0);
        let root = (-b_coef + disc.sqrt()) / (2.0 * a_coef);
        if root.is_finite() && root > TOL { root } else { d * ratio }
    } else if b_coef.abs() > 1e-9 {
        let root = -c_coef / b_coef;
        if root.is_finite() && root > TOL { root } else { d * ratio }
    } else {
        d * ratio
    };
    let k0 = k * (ratio * 2.0).clamp(0.1, 1.9);
    let k1 = (2.0 * k - k0).max(0.05 * k);
    let q0 = p0 + t0 * k0;
    let q1 = p1 - t1 * k1;
    let seg = q1 - q0;
    let seg_len = len3(seg);
    if seg_len <= TOL {
        return Ok(vec![arc_from_point_tangent_point(p0, t0, p1)?]);
    }
    let j = q0 + seg * (k0 / (k0 + k1));
    let arc1 = arc_from_point_tangent_point(p0, t0, j)?;
    let arc2 = arc_from_point_tangent_point(p1, -t1, j)?;
    // Reverse arc2 orientation so it flows j -> p1.
    let arc2_fwd = reverse_curve(&arc2)?;
    Ok(vec![arc1, arc2_fwd])
}

/// Exact single-degree elevation of a Bezier control polygon.
fn elevate_bezier_once(pts: &[Vec3]) -> Vec<Vec3> {
    let p = pts.len() - 1;
    let mut out = Vec::with_capacity(pts.len() + 1);
    out.push(pts[0]);
    for i in 1..=p {
        let alpha = (i as f64) / ((p + 1) as f64);
        out.push(pts[i - 1] * alpha + pts[i] * (1.0 - alpha));
    }
    out.push(pts[p]);
    out
}

/// Elevate a clamped curve in polynomial or homogeneous coordinates.
fn elevate_nurbs_degree(curve: &NurbsCurve, target_degree: usize) -> Result<NurbsCurve, BrepV2Error> {
    if target_degree <= curve.degree {
        return Ok(curve.clone());
    }
    let p = curve.degree;
    let (u_min, u_max) = curve.domain();
    let weight_delta = curve
        .control_points
        .iter()
        .map(|cp| (cp.weight - 1.0).abs())
        .fold(0.0_f64, f64::max);
    if weight_delta > 0.0
        && p > 0
        && curve.knots[..=p].iter().all(|&k| k == u_min)
        && curve.knots[curve.num_control_points()..].iter().all(|&k| k == u_max)
        && !curve.knots[p + 1..curve.num_control_points()]
            .windows(p + 1)
            .any(|w| w[0] == w[p])
    {
        let mut elevated = crate::curve_ops_r6::nurbs_change_degree(curve, target_degree)
            .map_err(|e| invalid("change_degree", e.to_string()))?;
        // Preserve the original endpoint poles exactly through the homogeneous round-trip.
        elevated.control_points[0] = curve.control_points[0];
        let last = elevated.num_control_points() - 1;
        elevated.control_points[last] = curve.control_points[curve.num_control_points() - 1];
        return Ok(elevated);
    }
    if weight_delta > 1e-12 {
        // Preserve the existing fit outside the continuous, clamped elevation case.
        return ops::nurbs_rebuild_curve(curve, target_degree, (curve.num_control_points() + (target_degree - curve.degree)).max(target_degree + 1))
            .map_err(|e| invalid("change_degree", e.to_string()));
    }
    // Collect distinct interior knots and their multiplicities.
    let mut unique_knots: Vec<(f64, usize)> = Vec::new();
    for &k in &curve.knots {
        if let Some(last) = unique_knots.last_mut() {
            if (k - last.0).abs() <= 1e-12 {
                last.1 += 1;
                continue;
            }
        }
        unique_knots.push((k, 1));
    }
    let mut work = curve.clone();
    // Insert interior knots up to multiplicity p to decompose into Bezier spans.
    let mut spans: Vec<f64> = Vec::new();
    for &(k, mult) in &unique_knots {
        spans.push(k);
        if k > u_min + 1e-12 && k < u_max - 1e-12 && mult < p {
            for _ in 0..(p - mult) {
                work = work
                    .insert_knot(k)
                    .map_err(|e| invalid("change_degree", e.to_string()))?;
            }
        }
    }
    let num_spans = spans.len().saturating_sub(1);
    if num_spans == 0 {
        return Err(invalid("change_degree", "degenerate knot vector"));
    }
    let mut new_cps: Vec<ControlPoint> = Vec::new();
    let mut new_knots: Vec<f64> = Vec::new();
    let t = target_degree;
    for _ in 0..=t {
        new_knots.push(spans[0]);
    }
    for s in 0..num_spans {
        let start_idx = s * p;
        let end_idx = (start_idx + p).min(work.control_points.len() - 1);
        let mut poly: Vec<Vec3> = work.control_points[start_idx..=end_idx]
            .iter()
            .map(|cp| cp.pos)
            .collect();
        while poly.len() < p + 1 {
            poly.push(*poly.last().unwrap_or(&Vec3::zero()));
        }
        for _ in p..t {
            poly = elevate_bezier_once(&poly);
        }
        if s == 0 {
            for pt in poly {
                new_cps.push(ControlPoint::unweighted(pt));
            }
        } else {
            for pt in poly.into_iter().skip(1) {
                new_cps.push(ControlPoint::unweighted(pt));
            }
        }
        if s + 1 < num_spans {
            for _ in 0..t {
                new_knots.push(spans[s + 1]);
            }
        }
    }
    for _ in 0..=t {
        new_knots.push(spans[num_spans]);
    }
    NurbsCurve::new(t, new_knots, new_cps, curve.closed)
        .map_err(|e| invalid("change_degree", e.to_string()))
}

fn match_clamped_end(curve: &NurbsCurve, at_end: bool) -> bool {
    let (lo, hi) = curve.domain();
    if at_end {
        curve.knots[curve.control_points.len()..].iter().all(|&u| u == hi)
    } else {
        curve.knots[..=curve.degree].iter().all(|&u| u == lo)
    }
}

fn match_regular_direction(v: Vec3) -> Option<Vec3> {
    let scale = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if !finite3(v) || scale == 0.0 { return None; }
    let scaled = Vec3::new(v.x / scale, v.y / scale, v.z / scale);
    Some(scaled * (1.0 / len3(scaled)))
}

fn match_g1_representable_handle(point:Vec3, direction:Vec3, preferred:f64) -> Option<Vec3> {
    let inward=match_regular_direction(direction)?;
    let fit=|delta:Vec3| {
        let pole=point+delta;
        let represented=match_regular_direction(pole-point)?;
        (represented.dot(inward)>0. && len3(represented.cross(inward))<=TOL).then_some(pole)
    };
    if let Some(pole)=fit(inward*preferred).or_else(||fit(direction)) {return Some(pole);}
    // On a coarse world grid an otherwise valid direction can vanish at
    // the old handle length. Find a represented local vector, not just a
    // theoretical normalized one, before reporting a tangent match.
    let axes=[inward.x,inward.y,inward.z];
    let origin=[point.x,point.y,point.z];
    let step=(0..3).filter(|&i|axes[i].abs()>TOL).map(|i|{
        let next=if axes[i]>0.{origin[i].next_up()}else{origin[i].next_down()};
        (next-origin[i]).abs()/axes[i].abs()
    }).fold(0.,f64::max);
    for base in [step,preferred.max(len3(direction))] {
        if !base.is_finite()||base<=0. {continue;}
        for shift in 0..=f64::MANTISSA_DIGITS{
            let length=base*2_f64.powi(shift as i32);
            if !length.is_finite(){break;}
            if let Some(pole)=fit(inward*length){return Some(pole);}
        }
    }
    None
}

/// Elevate the actual degree-one spans homogeneously. A seam pole must
/// not be the tangent handle: moving it would change the preceding rail.
fn match_g1_independent_handles(curve: NurbsCurve) -> Result<NurbsCurve, BrepV2Error> {
    if curve.degree!=1{return Ok(curve);}
    let mut controls=Vec::new();
    let mut knots=Vec::new();
    let mut previous=None;
    for (i,poles) in curve.control_points.windows(2).enumerate() {
        let (lo,hi)=(curve.knots[i+1],curve.knots[i+2]);
        if lo>=hi {continue;}
        let (a,b)=(poles[0],poles[1]);
        // Retain a full break across an empty knot interval rather than
        // concatenating distinct position/weight records.
        if previous==i.checked_sub(1) && previous.is_some() {
            knots.extend([lo;2]);
        } else {
            knots.extend([lo;3]);
            controls.push(a);
        }
        let (anchor,other)=if a.weight>=b.weight{(a,b)}else{(b,a)};
        let ratio=other.weight/anchor.weight;
        let fraction=ratio/(1.+ratio);
        let delta=other.pos-anchor.pos;
        let middle=if finite3(delta){anchor.pos+delta*fraction}
            else{anchor.pos*(1.-fraction)+other.pos*fraction};
        let weight=other.weight+(anchor.weight-other.weight)*0.5;
        controls.extend([ControlPoint::new(middle,weight),b]);
        previous=Some(i);
    }
    knots.extend([curve.domain().1;3]);
    NurbsCurve::new(2,knots,controls,curve.closed)
        .map_err(|e|invalid("match_curve",e.to_string()))
}

fn match_g1_same_direction(actual: Vec3, desired: Vec3) -> bool {
    match (match_regular_direction(actual), match_regular_direction(desired)) {
        (Some(a), Some(b)) => a.dot(b) > 0. && len3(a.cross(b)) <= TOL,
        _ => false,
    }
}

fn match_g1_end_pole(c: &NurbsCurve, end: bool, i: usize) -> Vec3 {
    c.control_points[if end { c.control_points.len() - 1 - i } else { i }].pos
}

fn match_g1_end_direction(c: &NurbsCurve, end: bool) -> Option<Vec3> {
    let point = match_g1_end_pole(c, end, 0);
    (1..=c.degree).map(|i| match_g1_end_pole(c, end, i) - point)
        .find(|&d| match_regular_direction(d).is_some())
}

fn exact_raised_match_rail(a: ControlPoint, b: ControlPoint, mid: ControlPoint) -> Option<bool> {
    use super::projection::Dyadic as D;
    let d = |x| D::from_f64(x).ok();
    let (wa, wb, wm) = (d(a.weight)?, d(b.weight)?, d(mid.weight)?);
    let twice_mid_weight = wm.add(wm).ok()?;
    if twice_mid_weight.sub(wa.add(wb).ok()?).ok()?.significand != 0 { return Some(false); }
    for (x,y,m) in [(a.pos.x,b.pos.x,mid.pos.x),(a.pos.y,b.pos.y,mid.pos.y),(a.pos.z,b.pos.z,mid.pos.z)] {
        let origin=d(x)?;
        let lifted=d(m)?.sub(origin).ok()?.mul(twice_mid_weight).ok()?;
        let expected=d(y)?.sub(origin).ok()?.mul(wb).ok()?;
        if lifted.sub(expected).ok()?.significand != 0 { return Some(false); }
    }
    Some(true)
}

fn match_g1_rail_handles(mut curve: NurbsCurve, end: bool) -> Result<NurbsCurve, BrepV2Error> {
    let spans = curve.control_points.windows(2).enumerate().filter(|(i,_)| curve.knots[i+1]<curve.knots[i+2])
        .map(|(i,poles)| (i,poles[0],poles[1])).collect::<Vec<_>>();
    let Some(&selected) = (if end { spans.last() } else { spans.first() }) else {
        return Err(invalid("match_curve", "curve has no active end span"));
    };
    let limit=super::session_curve_create::MAX_CONTROLS;
    let raised_count=2*spans.len()+1+spans.windows(2).filter(|w|w[0].0+1!=w[1].0).count();
    if raised_count<=limit {
        let raised = match_g1_independent_handles(curve.clone())?;
        let mut raised_index=0;
        let mut last=None;
        let mut untouched_exact=true;
        for (i,a,b) in spans {
            if last.is_some_and(|p|p+1!=i){raised_index+=1;}
            if i!=selected.0 && exact_raised_match_rail(a,b,raised.control_points[raised_index+1])!=Some(true) {
                untouched_exact=false;
                break;
            }
            raised_index+=2;
            last=Some(i);
        }
        if untouched_exact { return Ok(raised); }
    }
    // Only the selected rail is being shaped. Keep all other degree-one
    // records and intervals verbatim when elevated poles would round or
    // the whole chain could not fit the native control record.
    if curve.control_points.len()>=limit {
        return Err(invalid("match_curve","an additional independent end handle exceeds the native control count"));
    }
    let (i,a,b)=selected;
    let (lo,hi)=(curve.knots[i+1],curve.knots[i+2]);
    let middle=lo*0.5+hi*0.5;
    let knot=if lo<middle&&middle<hi {middle}else{lo.next_up()};
    if !(lo<knot&&knot<hi) {
        return Err(invalid("match_curve","cannot represent an independent handle inside the selected interval"));
    }
    let alpha=(knot-lo)/(hi-lo);
    let weight=(1.-alpha).mul_add(a.weight,alpha*b.weight);
    // The requested edit sets the new control position. The homogeneous
    // knot weight is independent of that edit.
    curve.knots.insert(i+2,knot);
    curve.control_points.insert(i+1,ControlPoint::new(a.pos,weight));
    Ok(curve)
}

fn match_g1_endpoint_scale(curve:&NurbsCurve,end:bool)->(f64,f64,f64,f64) {
    let n=curve.control_points.len();
    let (i,j,span)=if end{
        (n-1,n-2,curve.knots[n]-curve.knots[n-1])
    }else{
        (0,1,curve.knots[curve.degree+1]-curve.knots[curve.degree])
    };
    (curve.degree as f64,curve.control_points[i].weight,curve.control_points[j].weight,span)
}

fn match_g1_set_end(
    mut curve:NurbsCurve, original:&Curve3D,end:bool,meet:Vec3,direction:Vec3,keep_speed:bool,
)->Result<(Curve3D,Vec3),BrepV2Error>{
    let point=match_g1_end_pole(&curve,end,0);
    let old=match_g1_end_direction(&curve,end);
    if let Some(old)=old.filter(|&d|point==meet&&match_g1_same_direction(d,direction)){
        return Ok((original.clone(),old));
    }
    let existing=match_g1_end_pole(&curve,end,1)-meet;
    if curve.degree==1 && !keep_speed && match_g1_same_direction(existing,direction){
        let pole=if end{curve.control_points.len()-1}else{0};
        curve.control_points[pole].pos=meet;
        return Ok((validated_nurbs(curve)?,existing));
    }
    let previous_handle=match_g1_end_pole(&curve,end,1)-point;
    let old_scale=match_g1_endpoint_scale(&curve,end);
    let linear=curve.degree==1;
    let chord=len3(curve.end_point()-curve.start_point());
    if linear {curve=match_g1_rail_handles(curve,end)?;}
    let n=curve.control_points.len();
    let (i,j)=if end{(n-1,n-2)}else{(0,1)};
    // D_end = (degree / span) * (w_handle / w_end) * end_handle.
    // Refinement changes that scale; transport the original derivative,
    // not the original pole displacement. A stationary target only
    // supplies a geometric direction, rather than a nonzero speed.
    let desired=if keep_speed {
        let (p,w0,w1,lo)=old_scale;
        let (q,v0,v1,hi)=match_g1_endpoint_scale(&curve,end);
        let speed_matched=previous_handle*((p/q)*(w1/v1)*(v0/w0)*(hi/lo));
        if match_g1_same_direction(speed_matched,direction){speed_matched}else{direction}
    }else{direction};
    let preferred=if keep_speed{len3(desired)}else if linear{
        // Scaling the handle by the entire chain's chord would create a
        // long backward detour on a short terminal rail.
        len3(previous_handle)*0.5
    }else{len3(previous_handle).max(chord*0.1).max(TOL)};
    let translated=meet+desired;
    let handle=if keep_speed&&match_g1_same_direction(translated-meet,direction){Some(translated)}
        else{match_g1_representable_handle(meet,desired,preferred)};
    let pole=handle.ok_or_else(||invalid("match_curve","cannot represent the G1 tangent at the matched position"))?;
    curve.control_points[i].pos=meet;
    curve.control_points[j].pos=pole;
    Ok((validated_nurbs(curve)?,pole-meet))
}

/// 3. MatchCurve (G0/G1/G2 with optional average).
pub fn match_curve(
    source: &Curve3D,
    target: &Curve3D,
    continuity: u8,
    average: bool,
) -> Result<(Curve3D, Option<Curve3D>), BrepV2Error> {
    let mut ns = curve3d_to_nurbs(source)?;
    let mut nt = curve3d_to_nurbs(target)?;
    let cont = continuity.min(2);
    let open_endpoints=!ns.closed && !nt.closed && ns.degree > 0 && nt.degree > 0;
    if open_endpoints {
        // An unclamped curve's boundary is not its outer control pole.
        // Refine the same active spline domain before editing the end jet.
        for c in [&mut ns, &mut nt] {
            let (lo,hi)=c.domain();
            let zero_end_span=cont<2 && c.degree==1
                && (c.knots[2]==lo || c.knots[c.control_points.len()-1]==hi);
            if zero_end_span || !match_clamped_end(c, false) || !match_clamped_end(c, true) {
                *c = super::nurbs_endpoint_clamp::clamp_curve_ends(c)?;
            }
        }
        if cont == 2 && match_g2::clamped_open(&ns) && match_g2::clamped_open(&nt) {
            return match_g2::matched(ns, nt, average);
        }
    }
    let open_low=cont<2 && open_endpoints;
    let clamped_open = |c: &NurbsCurve| !c.closed && match_clamped_end(c, false) && match_clamped_end(c, true);
    let average_g1 = !open_low && average && cont == 1 && clamped_open(&ns) && clamped_open(&nt);
    let min_deg = (cont as usize + 1).max(1);
    if average_g1 {
        ns = match_g1_independent_handles(ns)?;
        nt = match_g1_independent_handles(nt)?;
    } else if !open_low && ns.degree < min_deg && ns.num_control_points() >= min_deg + 1 {
        ns = elevate_nurbs_degree(&ns, min_deg)?;
    } else if !open_low && ns.degree < min_deg {
        let count = (min_deg + 1).max(ns.num_control_points());
        ns = ops::nurbs_rebuild_curve(&ns, min_deg, count)
            .map_err(|e| invalid("match_curve", e.to_string()))?;
    }
    let ends=|c:&NurbsCurve|if open_low {
        // Positive rational weights do not change a clamped boundary pole.
        // Avoid a needless weighted multiply/divide at a survey origin.
        (match_g1_end_pole(c,false,0),match_g1_end_pole(c,true,0))
    }else{(c.start_point(),c.end_point())};
    let ((s0,s1),(t0,t1))=(ends(&ns),ends(&nt));
    let d10 = len3(s1 - t0);
    let d11 = len3(s1 - t1);
    let d00 = len3(s0 - t0);
    let d01 = len3(s0 - t1);
    let (s_at_end,t_at_start)=if open_low {
        // The two flags belong to one closest pair. Tied diagonal pairs
        // cannot be combined into a third, farther pair.
        let mut pair=(d10,true,true);
        for candidate in [(d11,true,false),(d00,false,true),(d01,false,false)] {
            if candidate.0<pair.0 {pair=candidate;}
        }
        (pair.1,pair.2)
    }else{
        let best = d10.min(d11).min(d00).min(d01);
        ((best - d10).abs() <= 0.0 || (best - d11).abs() <= 0.0,
         (best - d10).abs() <= 0.0 || (best - d00).abs() <= 0.0)
    };

    let s_u = if s_at_end { ns.domain().1 } else { ns.domain().0 };
    let t_u = if t_at_start { nt.domain().0 } else { nt.domain().1 };
    let sp = if open_low {if s_at_end{s1}else{s0}}else{ns.evaluate(s_u)};
    let tp = if open_low {if t_at_start{t0}else{t1}}else{nt.evaluate(t_u)};
    if open_low && cont==1 {
        let meet=if average&&sp!=tp{sp*0.5+tp*0.5}else{tp};
        let target_end=!t_at_start;
        let direction=match_g1_end_direction(&nt,target_end)
            .ok_or_else(||invalid("match_curve","target endpoint has no regular tangent"))?;
        // Verify the target's stored handle first. The source follows the
        // retained target direction, not an unrounded trial handle.
        let (target_output,actual)=if average{
            let (out,d)=match_g1_set_end(nt,target,target_end,meet,direction,true)?;
            (Some(out),d)
        }else{(None,direction)};
        let (source_output,_)=match_g1_set_end(ns,source,s_at_end,meet,-actual,false)?;
        return Ok((source_output,target_output));
    }
    let meet = if average { if open_low {if sp==tp{sp}else{sp*0.5+tp*0.5}}else{(sp+tp)*0.5} } else { tp };
    // At a clamped rational endpoint, positive weights and knot spans
    // scale the adjacent-pole direction without changing its orientation.
    // Move the target tangent handle with the endpoint for G1 Average.
    let target_handle = if average_g1 {
        let last = nt.control_points.len() - 1;
        let (i, j) = if t_at_start { (0, 1) } else { (last, last - 1) };
        let interior = nt.control_points[j].pos - nt.control_points[i].pos;
        let inward = match_regular_direction(interior)
            .ok_or_else(|| invalid("match_curve", "target endpoint has no regular tangent"))?;
        Some((j, interior, inward))
    } else {
        None
    };

    let mut cps = ns.control_points.clone();
    let n = cps.len();
    let idx0 = if s_at_end { n - 1 } else { 0 };
    let delta_p = meet - cps[idx0].pos;
    cps[idx0].pos = meet;

    if cont >= 1 && n >= 2 {
        let idx1 = if s_at_end { n - 2 } else { 1 };
        let outward = if let Some((_, _, target_inward)) = target_handle {
            // Interior directions at a smooth joint oppose one another,
            // regardless of the stored parameter orientation of either curve.
            Some(-target_inward)
        } else {
            unit_or_none(nt.derivative(t_u)).map(|t_unit| {
                if (s_at_end && t_at_start) || (!s_at_end && !t_at_start) {
                    -t_unit
                } else {
                    t_unit
                }
            })
        };
        if let Some(outward) = outward {
            let handle_len = len3(cps[idx1].pos - (meet - delta_p)).max(len3(s1 - s0) * 0.1).max(TOL);
            cps[idx1].pos = meet + outward * handle_len;
            if target_handle.is_some() && cps[idx1].pos == meet {
                return Err(invalid("match_curve", "source tangent handle collapses at the matched position"));
            }
        }
    }
    if cont >= 2 && n >= 3 {
        let idx1 = if s_at_end { n - 2 } else { 1 };
        let idx2 = if s_at_end { n - 3 } else { 2 };
        let target_d2 = nt.second_derivative(t_u);
        let p = ns.degree as f64;
        if p >= 2.0 && finite3(target_d2) {
            let scale = 1.0 / (p * (p - 1.0));
            let desired = cps[idx1].pos * 2.0 - meet + target_d2 * scale;
            if finite3(desired) {
                cps[idx2].pos = desired;
            }
        }
    }
    let out_s = NurbsCurve::new(ns.degree, ns.knots.clone(), cps, ns.closed)
        .map_err(|e| invalid("match_curve", e.to_string()))?;
    let out_t = if average {
        let mut tcps = nt.control_points.clone();
        let tn = tcps.len();
        let tidx = if t_at_start { 0 } else { tn - 1 };
        tcps[tidx].pos = meet;
        if let Some((neighbor, offset, _)) = target_handle {
            tcps[neighbor].pos = meet + offset;
            if tcps[neighbor].pos == meet {
                return Err(invalid("match_curve", "target tangent handle collapses at the matched position"));
            }
        }
        let updated = NurbsCurve::new(nt.degree, nt.knots.clone(), tcps, nt.closed)
            .map_err(|e| invalid("match_curve", e.to_string()))?;
        Some(validated_nurbs(updated)?)
    } else {
        None
    };
    Ok((validated_nurbs(out_s)?, out_t))
}

/// 4. ConnectCurves: extend/trim two curves along their nearest end tangents to meet.
pub fn connect_curves(a: &Curve3D, b: &Curve3D) -> Result<(Curve3D, Curve3D), BrepV2Error> {
    let na = curve3d_to_nurbs(a)?;
    let nb = curve3d_to_nurbs(b)?;
    let a_pts = [na.start_point(), na.end_point()];
    let b_pts = [nb.start_point(), nb.end_point()];
    let mut best = (f64::INFINITY, 1usize, 0usize);
    for (i, pa) in a_pts.iter().enumerate() {
        for (j, pb) in b_pts.iter().enumerate() {
            let d = len3(*pa - *pb);
            if d < best.0 {
                best = (d, i, j);
            }
        }
    }
    let pa = a_pts[best.1];
    let pb = b_pts[best.2];
    let ua = if best.1 == 0 { na.domain().0 } else { na.domain().1 };
    let ub = if best.2 == 0 { nb.domain().0 } else { nb.domain().1 };
    let da = unit_or_none(na.derivative(ua)).ok_or_else(|| invalid("connect", "zero tangent on A"))?;
    let db = unit_or_none(nb.derivative(ub)).ok_or_else(|| invalid("connect", "zero tangent on B"))?;
    // Outward rays from endpoints.
    let ra = if best.1 == 0 { -da } else { da };
    let rb = if best.2 == 0 { -db } else { db };
    // Closest points between lines pa + s*ra and pb + t*rb.
    let w = pa - pb;
    let b_dot = ra.dot(rb);
    let denom = 1.0 - b_dot * b_dot;
    let meet = if denom.abs() > 1e-8 {
        let d_dot = ra.dot(w);
        let e_dot = rb.dot(w);
        let s = (b_dot * e_dot - d_dot) / denom;
        let t = (e_dot - b_dot * d_dot) / denom;
        ((pa + ra * s) + (pb + rb * t)) * 0.5
    } else {
        (pa + pb) * 0.5
    };
    let set_end = |c: &Curve3D, nc: &NurbsCurve, at_start: bool, pt: Vec3| -> Result<Curve3D, BrepV2Error> {
        if let Curve3D::Line { start, end } = c {
            let (ns, ne) = if at_start { (pt, *end) } else { (*start, pt) };
            if len3(ne - ns) <= TOL {
                return Err(invalid("connect", "degenerate connected line"));
            }
            return Ok(Curve3D::Line { start: ns, end: ne });
        }
        let mut cps = nc.control_points.clone();
        let idx = if at_start { 0 } else { cps.len() - 1 };
        cps[idx].pos = pt;
        validated_nurbs(NurbsCurve::new(nc.degree, nc.knots.clone(), cps, nc.closed)
            .map_err(|e| invalid("connect", e.to_string()))?)
    };
    Ok((
        set_end(a, &na, best.1 == 0, meet)?,
        set_end(b, &nb, best.2 == 0, meet)?,
    ))
}

/// 5. ChangeDegree.
pub fn change_degree(curve: &Curve3D, degree: usize) -> Result<Curve3D, BrepV2Error> {
    let target = degree.clamp(1, 11);
    let nc = curve3d_to_nurbs(curve)?;
    if target > nc.degree {
        validated_nurbs(elevate_nurbs_degree(&nc, target)?)
    } else if target < nc.degree {
        let count = (nc.num_control_points()).max(target + 1);
        let rebuilt = ops::nurbs_rebuild_curve(&nc, target, count)
            .map_err(|e| invalid("change_degree", e.to_string()))?;
        validated_nurbs(rebuilt)
    } else {
        validated_nurbs(nc)
    }
}

/// 6. SimplifyCrv (detect exact line, circle/arc, or collinear polyline vertices).
pub fn simplify_crv(curve: &Curve3D, tolerance: f64) -> Result<Curve3D, BrepV2Error> {
    let tol = tolerance.max(1e-7);
    match curve {
        Curve3D::Line { .. } | Curve3D::Circle { .. } | Curve3D::Arc { .. } => return Ok(curve.clone()),
        _ => {}
    }
    let nc = curve3d_to_nurbs(curve)?;
    let (u0, u1) = nc.domain();
    let samples = 33usize;
    let pts: Vec<Vec3> = (0..samples)
        .map(|i| nc.evaluate(u0 + (u1 - u0) * (i as f64) / ((samples - 1) as f64)))
        .collect();
    let p_start = pts[0];
    let p_end = pts[samples - 1];
    // Test straight line.
    if let Some(dir) = unit_or_none(p_end - p_start) {
        let max_dev = pts
            .iter()
            .map(|p| len3((*p - p_start).cross(dir)))
            .fold(0.0_f64, f64::max);
        if max_dev <= tol && !nc.closed {
            return Ok(Curve3D::Line { start: p_start, end: p_end });
        }
    }
    // Test exact circle/arc from 3 well-spaced points.
    let p_mid = pts[samples / 2];
    let v1 = p_mid - p_start;
    let v2 = p_end - p_start;
    let n_raw = v1.cross(v2);
    if let Some(normal) = unit_or_none(n_raw) {
        let d1 = v1.dot(v1);
        let d2 = v2.dot(v2);
        let denom = 2.0 * n_raw.dot(n_raw);
        if denom > 1e-12 {
            let center = p_start + (n_raw.cross(v1) * d2 + v2.cross(n_raw) * d1) * (1.0 / denom);
            let r = len3(p_start - center);
            if r.is_finite() && r > TOL && r < 1e7 {
                let max_radial = pts
                    .iter()
                    .map(|p| (len3(*p - center) - r).abs())
                    .fold(0.0_f64, f64::max);
                let max_plane = pts
                    .iter()
                    .map(|p| (*p - center).dot(normal).abs())
                    .fold(0.0_f64, f64::max);
                if max_radial <= tol && max_plane <= tol {
                    let x_axis = unit_or_none(p_start - center).unwrap_or(Vec3::unit_x());
                    let y_axis = unit_or_none(normal.cross(x_axis)).unwrap_or(Vec3::unit_y());
                    let frame = plane_from_axes(center, x_axis, y_axis);
                    if nc.closed {
                        return Ok(Curve3D::Circle { frame, radius: r });
                    }
                    let mut sweep = (p_end - center).dot(y_axis).atan2((p_end - center).dot(x_axis));
                    if sweep <= 0.0 {
                        sweep += TAU;
                    }
                    return Ok(Curve3D::Arc {
                        frame,
                        radius: r,
                        angles: ParameterRange { min: 0.0, max: sweep },
                    });
                }
            }
        }
    }
    // Simplify collinear degree-1 polyline vertices.
    if nc.degree == 1 && nc.control_points.len() >= 3 {
        let mut kept: Vec<Vec3> = vec![nc.control_points[0].pos];
        for i in 1..(nc.control_points.len() - 1) {
            let prev = *kept.last().unwrap();
            let curr = nc.control_points[i].pos;
            let next = nc.control_points[i + 1].pos;
            if let Some(dir) = unit_or_none(next - prev) {
                if len3((curr - prev).cross(dir)) <= tol {
                    continue;
                }
            }
            kept.push(curr);
        }
        kept.push(nc.control_points.last().unwrap().pos);
        if kept.len() < nc.control_points.len() {
            return polyline_curve3d(&kept, nc.closed);
        }
    }
    Ok(curve.clone())
}

/// 7. ProjectToCPlane.
pub fn project_to_cplane(curve: &Curve3D, plane: Plane) -> Result<Curve3D, BrepV2Error> {
    let n = unit_or_none(plane.normal).ok_or_else(|| invalid("plane", "degenerate plane normal"))?;
    let proj = |p: Vec3| p - n * (p - plane.origin).dot(n);
    match curve {
        Curve3D::Line { start, end } => {
            let ps = proj(*start);
            let pe = proj(*end);
            if len3(pe - ps) <= TOL {
                return Err(invalid("project_to_cplane", "line projects to a single point"));
            }
            Ok(Curve3D::Line { start: ps, end: pe })
        }
        other => {
            let nc = curve3d_to_nurbs(other)?;
            let cps: Vec<ControlPoint> = nc
                .control_points
                .iter()
                .map(|cp| ControlPoint::new(proj(cp.pos), cp.weight))
                .collect();
            let out = NurbsCurve::new(nc.degree, nc.knots.clone(), cps, nc.closed)
                .map_err(|e| invalid("project_to_cplane", e.to_string()))?;
            validated_nurbs(out)
        }
    }
}

/// 8. TweenCurves.
pub fn tween_curves(a: &Curve3D, b: &Curve3D, count: usize) -> Result<Vec<Curve3D>, BrepV2Error> {
    let count = count.clamp(1, 64);
    let na = curve3d_to_nurbs(a)?;
    let mut nb = curve3d_to_nurbs(b)?;
    // Align direction so start pairs with start.
    let same = len3(na.start_point() - nb.start_point()) + len3(na.end_point() - nb.end_point());
    let flip = len3(na.start_point() - nb.end_point()) + len3(na.end_point() - nb.start_point());
    if flip < same {
        nb = nb.reverse();
    }
    let samples = 32usize;
    let (a0, a1) = na.domain();
    let (b0, b1) = nb.domain();
    let both_linear = na.degree == 1 && nb.degree == 1 && na.num_control_points() == 2 && nb.num_control_points() == 2;
    let mut out = Vec::with_capacity(count);
    for i in 1..=count {
        let t = (i as f64) / ((count + 1) as f64);
        if both_linear {
            let p0 = na.start_point() * (1.0 - t) + nb.start_point() * t;
            let p1 = na.end_point() * (1.0 - t) + nb.end_point() * t;
            out.push(Curve3D::Line { start: p0, end: p1 });
        } else {
            let pts: Vec<Vec3> = (0..samples)
                .map(|j| {
                    let s = (j as f64) / ((samples - 1) as f64);
                    let pa = na.evaluate(a0 + (a1 - a0) * s);
                    let pb = nb.evaluate(b0 + (b1 - b0) * s);
                    pa * (1.0 - t) + pb * t
                })
                .collect();
            let c = NurbsCurve::interpolate_cubic(&pts, na.closed && nb.closed)
                .map_err(|e| invalid("tween_curves", e.to_string()))?;
            out.push(validated_nurbs(c)?);
        }
    }
    Ok(out)
}

/// 9. OffsetMultiple (exact Line / Circle / Arc offset, else smooth NURBS offset).
pub fn offset_one(curve: &Curve3D, distance: f64, samples: usize) -> Result<Curve3D, BrepV2Error> {
    if !distance.is_finite() {
        return Err(invalid("distance", "offset distance is not representable"));
    }
    if distance.abs() <= TOL {
        return Ok(curve.clone());
    }
    match curve {
        Curve3D::Line { start, end } => {
            let d = *end - *start;
            let xy = d.x.hypot(d.y);
            let n = if xy > TOL {
                Vec3::new(-d.y / xy, d.x / xy, 0.0)
            } else {
                Vec3::unit_x()
            };
            Ok(Curve3D::Line {
                start: *start + n * distance,
                end: *end + n * distance,
            })
        }
        Curve3D::Circle { frame, radius } => {
            let nr = radius + distance;
            if nr <= TOL {
                return Err(invalid("distance", "offset collapses circle radius"));
            }
            Ok(Curve3D::Circle { frame: *frame, radius: nr })
        }
        Curve3D::Arc { frame, radius, angles } => {
            let nr = radius + distance;
            if nr <= TOL {
                return Err(invalid("distance", "offset collapses arc radius"));
            }
            Ok(Curve3D::Arc { frame: *frame, radius: nr, angles: *angles })
        }
        other => {
            let nc = curve3d_to_nurbs(other)?;
            let off = ops::nurbs_offset_planar_curve(&nc, distance, samples.clamp(8, 256));
            validated_nurbs(off)
        }
    }
}

/// 10. Crv2View.
pub fn crv_2view(plan: &Curve3D, elevation: &Curve3D, samples: usize) -> Result<Curve3D, BrepV2Error> {
    let np = curve3d_to_nurbs(plan)?;
    let ne = curve3d_to_nurbs(elevation)?;
    let c = ops::nurbs_crv_2view(&np, &ne, samples.clamp(8, 256))
        .map_err(|e| invalid("crv_2view", e.to_string()))?;
    validated_nurbs(c)
}

/// 12. DupBorder: extract all naked boundary edges of a B-Rep body.
pub fn dup_border(body: &BrepBodyV2) -> Result<Vec<Curve3D>, BrepV2Error> {
    let mut coedge_counts: HashMap<&str, usize> = HashMap::new();
    for coedge in &body.coedges {
        *coedge_counts.entry(coedge.edge.0.as_str()).or_insert(0) += 1;
    }
    let mut naked = Vec::new();
    for edge in &body.edges {
        if coedge_counts.get(edge.id.0.as_str()).copied().unwrap_or(0) == 1 {
            naked.push(edit_subobject::extract_edge(body, &edge.id, Vec3::zero())?);
        }
    }
    if naked.is_empty() {
        return Err(invalid("dup_border", "body has no naked border edges"));
    }
    Ok(naked)
}

/// 13. ReverseCurve.
pub fn reverse_curve(curve: &Curve3D) -> Result<Curve3D, BrepV2Error> {
    match curve {
        Curve3D::Line { start, end } => Ok(Curve3D::Line { start: *end, end: *start }),
        Curve3D::Circle { frame, radius } => {
            let flipped = plane_from_axes(frame.origin, frame.x_axis, -frame.y_axis);
            Ok(Curve3D::Circle { frame: flipped, radius: *radius })
        }
        Curve3D::Arc { frame, radius, angles } => {
            let mid = 0.5 * (angles.min + angles.max);
            let sweep = angles.max - angles.min;
            let x_rot = frame.x_axis * mid.cos() + frame.y_axis * mid.sin();
            let y_rot = -frame.x_axis * mid.sin() + frame.y_axis * mid.cos();
            let flipped = plane_from_axes(frame.origin, x_rot, -y_rot);
            Ok(Curve3D::Arc {
                frame: flipped,
                radius: *radius,
                angles: ParameterRange { min: -0.5 * sweep, max: 0.5 * sweep },
            })
        }
        other => {
            let nc = curve3d_to_nurbs(other)?;
            validated_nurbs(nc.reverse())
        }
    }
}

/// 14. FitCrv.
pub fn fit_crv(curve: &Curve3D, degree: usize, tolerance: f64) -> Result<Curve3D, BrepV2Error> {
    if matches!(curve, Curve3D::Line { .. }) {
        return Ok(curve.clone());
    }
    let deg = degree.clamp(1, 7);
    let tol = tolerance.max(1e-6);
    let nc = curve3d_to_nurbs(curve)?;
    let (u0, u1) = nc.domain();
    let check_n = 48usize;
    let ref_pts: Vec<Vec3> = (0..check_n)
        .map(|i| nc.evaluate(u0 + (u1 - u0) * (i as f64) / ((check_n - 1) as f64)))
        .collect();
    let mut best = nc.clone();
    let mut count = (deg + 1).max(4);
    while count <= 128 {
        if let Ok(cand) = ops::nurbs_rebuild_curve(&nc, deg, count) {
            let max_err = ref_pts
                .iter()
                .map(|p| cand.closest_param(*p).2)
                .fold(0.0_f64, f64::max);
            best = cand;
            if max_err <= tol {
                break;
            }
        }
        count = (count * 2).min(129);
        if count == 129 {
            break;
        }
    }
    validated_nurbs(best)
}

/// 15. FairCurve (smooth interior control points within tolerance).
pub fn fair_curve(curve: &Curve3D, tolerance: f64, iterations: usize) -> Result<Curve3D, BrepV2Error> {
    let nc = curve3d_to_nurbs(curve)?;
    let n = nc.control_points.len();
    if n < 3 {
        return validated_nurbs(nc);
    }
    let tol = tolerance.max(1e-6);
    let iters = iterations.clamp(1, 20);
    let orig: Vec<Vec3> = nc.control_points.iter().map(|cp| cp.pos).collect();
    let mut cps = nc.control_points.clone();
    for _ in 0..iters {
        let prev: Vec<Vec3> = cps.iter().map(|cp| cp.pos).collect();
        for i in 1..(n - 1) {
            let avg = (prev[i - 1] + prev[i + 1]) * 0.5;
            let moved = prev[i] * 0.5 + avg * 0.5;
            let offset = moved - orig[i];
            let d = len3(offset);
            cps[i].pos = if d > tol {
                orig[i] + offset * (tol / d)
            } else {
                moved
            };
        }
    }
    validated_nurbs(NurbsCurve::new(nc.degree, nc.knots.clone(), cps, nc.closed)
        .map_err(|e| invalid("fair_curve", e.to_string()))?)
}

/// 16. SubCrv (extract sub-curve on normalized parameter range `[0, 1]`).
pub fn sub_crv(curve: &Curve3D, start_param: f64, end_param: f64) -> Result<Curve3D, BrepV2Error> {
    let a = start_param.clamp(0.0, 1.0);
    let b = end_param.clamp(0.0, 1.0);
    let (t0, t1) = if a <= b { (a, b) } else { (b, a) };
    if (t1 - t0) <= 1e-6 {
        return Err(invalid("sub_crv", "sub-curve parameter span is too small"));
    }
    match curve {
        Curve3D::Line { start, end } => {
            let p0 = *start + (*end - *start) * t0;
            let p1 = *start + (*end - *start) * t1;
            Ok(Curve3D::Line { start: p0, end: p1 })
        }
        Curve3D::Arc { frame, radius, angles } => {
            let span = angles.max - angles.min;
            Ok(Curve3D::Arc {
                frame: *frame,
                radius: *radius,
                angles: ParameterRange {
                    min: angles.min + span * t0,
                    max: angles.min + span * t1,
                },
            })
        }
        other => {
            let nc = curve3d_to_nurbs(other)?;
            let (u0, u1) = nc.domain();
            let sub = nc
                .subcurve(u0 + (u1 - u0) * t0, u0 + (u1 - u0) * t1)
                .map_err(|e| invalid("sub_crv", e.to_string()))?;
            validated_nurbs(sub)
        }
    }
}

/// 17. CurveBoolean (true 2D planar region boolean via `curve_2d::curve_boolean_2d`).
/// Preserves concave corners for crossing rectangles / orthogonal loops; falls back
/// to individual closed loops if an input is not supported by the analytic 2D solver.
pub fn curve_boolean(
    curves: &[Curve3D],
    mode: CurveBooleanModeV2,
    combine_regions: bool,
) -> Result<Vec<Curve3D>, BrepV2Error> {
    use super::curve_2d::{curve_boolean_2d, Curve2D, CurveBoolean2D, CurveSense2D};
    if curves.is_empty() {
        return Err(invalid("curve_boolean", "select at least one curve"));
    }
    let mut z0 = 0.0;
    let mut analytic_loops: Vec<Vec<Curve2D>> = Vec::with_capacity(curves.len());
    let mut fallback_loops: Vec<Vec<Vec3>> = Vec::with_capacity(curves.len());
    let mut all_analytic = true;

    for (idx, c) in curves.iter().enumerate() {
        match c {
            Curve3D::Circle { frame, radius } => {
                if idx == 0 {
                    z0 = frame.origin.z;
                }
                analytic_loops.push(vec![Curve2D::Circle {
                    center: [frame.origin.x, frame.origin.y],
                    radius: *radius,
                    sense: CurveSense2D::Forward,
                }]);
                let n = 32usize;
                fallback_loops.push(
                    (0..n)
                        .map(|i| {
                            let a = TAU * (i as f64) / (n as f64);
                            Vec3::new(
                                frame.origin.x + radius * a.cos(),
                                frame.origin.y + radius * a.sin(),
                                z0,
                            )
                        })
                        .collect(),
                );
            }
            other => {
                let nc = curve3d_to_nurbs(other)?;
                let is_poly = nc.degree == 1 && nc.num_control_points() >= 3;
                let mut pts: Vec<Vec3> = if is_poly {
                    nc.control_points.iter().map(|cp| cp.pos).collect()
                } else {
                    let (u0, u1) = nc.domain();
                    let n = 32usize;
                    (0..n)
                        .map(|i| nc.evaluate(u0 + (u1 - u0) * (i as f64) / (n as f64)))
                        .collect()
                };
                if idx == 0 {
                    z0 = pts[0].z;
                }
                if pts.len() >= 2 && len3(*pts.first().unwrap() - *pts.last().unwrap()) <= 1e-7 {
                    pts.pop();
                }
                if pts.len() >= 3 && is_poly {
                    let segs: Vec<Curve2D> = (0..pts.len())
                        .map(|i| {
                            let a = pts[i];
                            let b = pts[(i + 1) % pts.len()];
                            Curve2D::Line { start: [a.x, a.y], end: [b.x, b.y] }
                        })
                        .collect();
                    analytic_loops.push(segs);
                } else {
                    all_analytic = false;
                }
                fallback_loops.push(pts.into_iter().map(|p| Vec3::new(p.x, p.y, z0)).collect());
            }
        }
    }

    if (combine_regions || mode != CurveBooleanModeV2::Union) && all_analytic && analytic_loops.len() >= 2 {
        let op = match mode {
            CurveBooleanModeV2::Union => CurveBoolean2D::Union,
            CurveBooleanModeV2::Difference => CurveBoolean2D::Difference,
            CurveBooleanModeV2::Intersection => CurveBoolean2D::Intersection,
        };
        let mut acc = vec![analytic_loops[0].clone()];
        let mut ok = true;
        for rhs in &analytic_loops[1..] {
            let mut next_acc = Vec::new();
            for lhs in &acc {
                match curve_boolean_2d(lhs, rhs, op) {
                    Ok(regions) => {
                        for r in regions {
                            next_acc.push(r.outer);
                        }
                    }
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                break;
            }
            acc = next_acc;
        }
        if ok && !acc.is_empty() {
            let mut out = Vec::with_capacity(acc.len());
            for loop_2d in acc {
                if loop_2d.len() == 1 {
                    if let Curve2D::Circle { center, radius, .. } = loop_2d[0] {
                        let frame = Plane::from_origin_normal(
                            Vec3::new(center[0], center[1], z0),
                            Vec3::unit_z(),
                        );
                        out.push(Curve3D::Circle { frame, radius });
                        continue;
                    }
                }
                let mut pts3d: Vec<Vec3> = Vec::with_capacity(loop_2d.len());
                for seg in &loop_2d {
                    match seg {
                        Curve2D::Line { start, .. } => {
                            pts3d.push(Vec3::new(start[0], start[1], z0));
                        }
                        Curve2D::Arc { center, radius, min, max, sense } => {
                            let (a0, a1) = match sense {
                                CurveSense2D::Forward => (*min, *max),
                                CurveSense2D::Reversed => (*max, *min),
                            };
                            let steps = 8usize;
                            for i in 0..steps {
                                let t = (i as f64) / (steps as f64);
                                let a = a0 + (a1 - a0) * t;
                                pts3d.push(Vec3::new(center[0] + radius * a.cos(), center[1] + radius * a.sin(), z0));
                            }
                        }
                        Curve2D::Circle { center, radius, .. } => {
                            let steps = 32usize;
                            for i in 0..steps {
                                let a = TAU * (i as f64) / (steps as f64);
                                pts3d.push(Vec3::new(center[0] + radius * a.cos(), center[1] + radius * a.sin(), z0));
                            }
                        }
                    }
                }
                if pts3d.len() >= 3 {
                    out.push(polyline_curve3d(&pts3d, true)?);
                }
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
    }

    let mut out = Vec::with_capacity(fallback_loops.len());
    for pts3d in fallback_loops {
        if pts3d.len() >= 3 {
            out.push(polyline_curve3d(&pts3d, true)?);
        }
    }
    Ok(out)
}

/// Output plan returned by `evaluate_extra_curve_op`.
pub struct ExtraCurveEval {
    pub created: Vec<Curve3D>,
    pub updated: Vec<(EntityIdV2, Curve3D)>,
    pub removed: Vec<EntityIdV2>,
}

pub fn evaluate_extra_curve_op<FC, FB>(
    op: &ExtraCurveOpV2,
    get_curve: FC,
    get_body: FB,
) -> Result<ExtraCurveEval, BrepV2Error>
where
    FC: Fn(&EntityIdV2) -> Result<Curve3D, BrepV2Error>,
    FB: Fn(&BodyId) -> Result<BrepBodyV2, BrepV2Error>,
{
    let mut created = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();

    match op {
        ExtraCurveOpV2::CrvSeam { source, fraction } => {
            let original = get_curve(source)?;
            let curve = seam::change(&original, seam::Station::Fraction(*fraction))?;
            if curve != original {
                updated.push((source.clone(), curve));
            }
        }
        ExtraCurveOpV2::CrvSeamAtPoint { source, point } => {
            let original = get_curve(source)?;
            let curve = seam::change(&original, seam::Station::Point(*point))?;
            if curve != original {
                updated.push((source.clone(), curve));
            }
        }
        ExtraCurveOpV2::BlendCrv { a, b, g2, bulge_a, bulge_b } => {
            created.push(blend_crv(&get_curve(a)?, &get_curve(b)?, *g2, *bulge_a, *bulge_b)?);
        }
        ExtraCurveOpV2::ArcBlend { a, b, ratio } => {
            created.extend(arc_blend(&get_curve(a)?, &get_curve(b)?, *ratio)?);
        }
        ExtraCurveOpV2::MatchCurve { source, target, continuity, average, delete_input } => {
            let (old_s,old_t)=(get_curve(source)?,get_curve(target)?);
            let (new_s, new_t) = match_curve(&old_s,&old_t,*continuity,*average)?;
            if *delete_input {
                let open=|c:&Curve3D|matches!(c,Curve3D::Line{..}|Curve3D::Arc{..})
                    ||matches!(c,Curve3D::NurbsCurve{curve} if !curve.closed&&curve.degree>0);
                let skip_unchanged=*continuity==1 && open(&old_s) && open(&old_t);
                if !skip_unchanged || new_s!=old_s {updated.push((source.clone(), new_s));}
                if let Some(t_curve) = new_t {
                    if !skip_unchanged || t_curve!=old_t {updated.push((target.clone(), t_curve));}
                }
            } else {
                created.push(new_s);
                if let Some(t_curve) = new_t {
                    created.push(t_curve);
                }
            }
        }
        ExtraCurveOpV2::ConnectCurves { a, b, delete_input } => {
            let (na, nb) = connect_curves(&get_curve(a)?, &get_curve(b)?)?;
            if *delete_input {
                updated.push((a.clone(), na));
                updated.push((b.clone(), nb));
            } else {
                created.push(na);
                created.push(nb);
            }
        }
        ExtraCurveOpV2::ChangeDegree { sources, degree, delete_input } => {
            for id in sources {
                let c = change_degree(&get_curve(id)?, *degree)?;
                if *delete_input {
                    updated.push((id.clone(), c));
                } else {
                    created.push(c);
                }
            }
        }
        ExtraCurveOpV2::SimplifyCrv { sources, tolerance, delete_input } => {
            for id in sources {
                let c = simplify_crv(&get_curve(id)?, *tolerance)?;
                if *delete_input {
                    updated.push((id.clone(), c));
                } else {
                    created.push(c);
                }
            }
        }
        ExtraCurveOpV2::ProjectToCPlane { sources, plane, delete_input } => {
            for id in sources {
                let c = project_to_cplane(&get_curve(id)?, *plane)?;
                if *delete_input {
                    updated.push((id.clone(), c));
                } else {
                    created.push(c);
                }
            }
        }
        ExtraCurveOpV2::TweenCurves { a, b, count } => {
            created.extend(tween_curves(&get_curve(a)?, &get_curve(b)?, *count)?);
        }
        ExtraCurveOpV2::OffsetMultiple { sources, distance, count, samples, both_sides } => {
            if *count == 0 {
                return Err(invalid("count", "expected at least one offset"));
            }
            let sides = if *both_sides { 2 } else { 1 };
            if sources.len().saturating_mul(*count).saturating_mul(sides) > MAX_OUTPUTS {
                return Err(invalid("outputs", "operation exceeds 256 curve outputs"));
            }
            for id in sources {
                let base = get_curve(id)?;
                for step in 1..=*count {
                    let d = *distance * step as f64;
                    created.push(offset_one(&base, d, *samples)?);
                    if *both_sides {
                        created.push(offset_one(&base, -d, *samples)?);
                    }
                }
            }
        }
        ExtraCurveOpV2::Crv2View { plan, elevation, samples } => {
            created.push(crv_2view(&get_curve(plan)?, &get_curve(elevation)?, *samples)?);
        }
        ExtraCurveOpV2::DupEdge { targets, bodies } => {
            for target in targets {
                let body = get_body(&target.body)?;
                created.push(edit_subobject::extract_edge(&body, &target.edge, Vec3::zero())?);
            }
            for bid in bodies {
                let body = get_body(bid)?;
                for edge in &body.edges {
                    if created.len() >= MAX_OUTPUTS {
                        break;
                    }
                    created.push(edit_subobject::extract_edge(&body, &edge.id, Vec3::zero())?);
                }
            }
        }
        ExtraCurveOpV2::DupBorder { bodies } => {
            for bid in bodies {
                let body = get_body(bid)?;
                created.extend(dup_border(&body)?);
            }
        }
        ExtraCurveOpV2::ReverseCurve { sources } => {
            for id in sources {
                updated.push((id.clone(), reverse_curve(&get_curve(id)?)?));
            }
        }
        ExtraCurveOpV2::FitCrv { sources, degree, tolerance, delete_input } => {
            for id in sources {
                let c = fit_crv(&get_curve(id)?, *degree, *tolerance)?;
                if *delete_input {
                    updated.push((id.clone(), c));
                } else {
                    created.push(c);
                }
            }
        }
        ExtraCurveOpV2::FairCurve { sources, tolerance, iterations, delete_input } => {
            for id in sources {
                let c = fair_curve(&get_curve(id)?, *tolerance, *iterations)?;
                if *delete_input {
                    updated.push((id.clone(), c));
                } else {
                    created.push(c);
                }
            }
        }
        ExtraCurveOpV2::SubCrv { source, start_param, end_param } => {
            created.push(sub_crv(&get_curve(source)?, *start_param, *end_param)?);
        }
        ExtraCurveOpV2::CurveBoolean { sources, mode, combine_regions, delete_input } => {
            let mut curves = Vec::with_capacity(sources.len());
            for id in sources {
                curves.push(get_curve(id)?);
            }
            created.extend(curve_boolean(&curves, *mode, *combine_regions)?);
            if *delete_input {
                let mut seen = HashSet::new();
                for id in sources {
                    if seen.insert(id.0.clone()) {
                        removed.push(id.clone());
                    }
                }
            }
        }
    }

    if created.len() > MAX_OUTPUTS {
        return Err(invalid("outputs", "operation exceeds 256 curve outputs"));
    }
    Ok(ExtraCurveEval { created, updated, removed })
}
