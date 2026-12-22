//! Equal *length*, never equal NURBS parameter or equal render-chord length.
//! Only native linear and circular supports admit our closed-form station
//! calculation. Coordinates are binary64 evaluations of those supports;
//! reject scales where our roundoff allowance exceeds model tolerance.
use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};
use tomo_geom::Plane;

enum Support {
    Chain(Vec<Vec3>, Vec<f64>),
    Circular {
        frame: Plane,
        radius: f64,
        lo: f64,
        hi: f64,
    },
}
fn max_coord(p: Vec3) -> f64 {
    p.x.abs().max(p.y.abs()).max(p.z.abs())
}
fn err_bound(scale: f64, ops: usize) -> Result<()> {
    if !scale.is_finite() || scale * (ops as f64) * f64::EPSILON > GEOMETRY_TOLERANCE {
        return Err(unsupported(
            "Divide coordinate or length precision is outside the model tolerance",
        ));
    }
    Ok(())
}
fn extent(v: Vec3) -> f64 {
    let s = max_coord(v);
    if s == 0. {
        return 0.;
    }
    let (x, y, z) = (v.x / s, v.y / s, v.z / s);
    s * (x * x + y * y + z * z).sqrt()
}
fn linear_chain(p: Vec<Vec3>, closed: bool) -> Result<(Support, f64, bool)> {
    let mut sum = 0.;
    let mut correction = 0.;
    let mut ends = Vec::with_capacity(p.len());
    for pair in p.windows(2) {
        let n = extent(pair[1] - pair[0]);
        if !n.is_finite() || n <= GEOMETRY_TOLERANCE {
            return Err(bad("invalid or collapsed division span"));
        }
        let y = n - correction;
        let next = sum + y;
        correction = (next - sum) - y;
        if !next.is_finite() || next <= sum {
            return Err(bad("unrepresentable cumulative length"));
        }
        sum = next;
        ends.push(sum);
    }
    err_bound(p.iter().copied().map(max_coord).fold(sum, f64::max), 32)?;
    Ok((Support::Chain(p, ends), sum, closed))
}
fn support(c: &Curve3D) -> Result<(Support, f64, bool)> {
    match c{
        Curve3D::Line{start,end}=>linear_chain(vec![*start,*end],false),
        Curve3D::NurbsCurve{curve:n} if check_poly(n)=>linear_chain(n.control_points.iter().map(|p|p.pos).collect(),n.closed),
        Curve3D::Arc{..}|Curve3D::Circle{..}=>{
            let (frame,radius,lo,hi,closed)=match c{
                Curve3D::Arc{frame,radius,angles} => (*frame,*radius,angles.min,angles.max,false),
                Curve3D::Circle{frame,radius} =>(*frame,*radius,0.,TAU,true),
                _=>return Err(bad("unreachable circular support"))
            };
            if !(-TAU..=TAU).contains(&lo)||!(hi>lo && hi-lo<=TAU) {return Err(unsupported("Divide requires a finite principal-turn arc"));}
            let len=(hi-lo)*radius;
            if !len.is_finite()||len<=GEOMETRY_TOLERANCE{return Err(bad("invalid circular support length"));}
            // A narrow arc may have a short length but enormous absolute radius.
            // Include radius, placement and admitted rigid-basis roundoff; a
            // length-only guard would grant subnanometre accuracy in that case.
            let scale=4.*max_coord(frame.origin)+512.*radius+32.*len;
            err_bound(scale,1)?;
            Ok((Support::Circular{frame,radius,lo,hi},len,closed||hi-lo==TAU))
        }
        _=>Err(unsupported("Divide has exact length stations only on lines, linear polylines and circular supports; no sampled length fallback"))
    }
}
/// Deterministic sin/cos on at most two principal turns. Range reduction puts
/// |x| <= pi/4; after 12 Taylor terms the omitted term is < 2e-29. The
/// floating point operation bound plus frame evaluation is checked at input.
fn unit_angle(a: f64) -> (f64, f64) {
    let i = (a / FRAC_PI_2).round() as i32;
    let x = a - i as f64 * FRAC_PI_2;
    let (mut sin, mut cos, mut st, mut ct) = (x, 1., x, 1.);
    let neg = -x * x;
    for k in 1..=12 {
        let n = 2. * (k as f64);
        st *= neg / (n * (n + 1.));
        ct *= neg / ((n - 1.) * n);
        sin += st;
        cos += ct;
    }
    match i.rem_euclid(4) {
        0 => (cos, sin),
        1 => (-sin, cos),
        2 => (-cos, -sin),
        _ => (sin, -cos),
    }
}
fn point(s: &Support, at: f64, total: f64) -> Result<Vec3> {
    let p = match s {
        Support::Chain(p, ends) => {
            if at == 0. {
                return Ok(p[0]);
            }
            if at == total {
                return Ok(*p.last().ok_or_else(|| bad("empty divide chain"))?);
            }
            let i = ends.partition_point(|&v| v < at);
            let next = ends.get(i).ok_or_else(|| bad("division beyond curve"))?;
            if *next == at {
                return Ok(p[i + 1]);
            }
            let prev = if i == 0 { 0. } else { ends[i - 1] };
            let u = (at - prev) / (*next - prev);
            p[i] + (p[i + 1] - p[i]) * u
        }
        Support::Circular {
            frame,
            radius,
            lo,
            hi,
        } => {
            let a = if at == 0. {
                *lo
            } else if at == total {
                *hi
            } else {
                *lo + (*hi - *lo) * (at / total)
            };
            let (x, y) = unit_angle(a);
            frame.origin + frame.x_axis * (radius * x) + frame.y_axis * (radius * y)
        }
    };
    checked_point(p)?;
    Ok(p)
}
pub(super) fn nodes(
    curve: &Curve3D,
    division: &ArchitectDivisionV2,
    mark: bool,
    remaining: usize,
) -> Result<Vec<Vec3>> {
    let (s, total, closed) = support(curve)?;
    let mut stations = Vec::with_capacity(remaining.min(32));
    let mut add = |x: f64| -> Result<()> {
        if stations.len() >= remaining {
            return Err(bad(
                "Divide cannot generate more than 256 points in one batch",
            ));
        }
        if stations
            .last()
            .is_some_and(|p: &f64| x - *p <= GEOMETRY_TOLERANCE)
        {
            return Err(bad("adjacent division stations are below model tolerance"));
        }
        stations.push(x);
        Ok(())
    };
    if mark {
        add(0.)?;
    }
    match *division {
        ArchitectDivisionV2::Count { segments: n } => {
            if !(1..=257).contains(&n) || total / (n as f64) <= GEOMETRY_TOLERANCE {
                return Err(bad("unsupported count or sub-tolerance segment length"));
            }
            for j in 1..n {
                add(total * (j as f64 / n as f64))?;
            }
        }
        ArchitectDivisionV2::Length { spacing } => {
            if !spacing.is_finite() || spacing <= GEOMETRY_TOLERANCE {
                return Err(bad("expected positive spacing above model tolerance"));
            }
            if total / spacing > 257. {
                return Err(bad("Divide spacing exceeds point limit"));
            }
            // Compare in station space, and never emit a second periodic seam.
            // A near-coincident last station is the endpoint, not an extra node.
            for j in 1..=257 {
                let d = spacing * j as f64;
                if d >= total || total - d <= GEOMETRY_TOLERANCE {
                    break;
                }
                add(d)?;
            }
        }
    }
    if mark && !closed {
        add(total)?;
    }
    if stations.is_empty() {
        return Err(bad("no interior division stations with MarkEnds disabled"));
    }
    stations.into_iter().map(|t| point(&s, t, total)).collect()
}
