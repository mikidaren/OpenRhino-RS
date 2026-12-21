//! Outward arithmetic on stored binary64 coordinates. Every reported interval
//! encloses an analytic quantity; no chord sampling, tessellation or AABB area.
use std::collections::BTreeMap;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BrepBodyV2, Curve3D, PCurve2D, ShellKind, Surface3D};

type R = Result<[f64; 2], &'static str>;
#[derive(Clone, Copy)]
struct Iv(f64, f64);
impl Iv {
    fn pt(a: f64) -> Self {
        Self(a, a)
    }
    fn add(self, b: Self) -> Self {
        Self((self.0 + b.0).next_down(), (self.1 + b.1).next_up())
    }
    fn sub(self, b: Self) -> Self {
        Self((self.0 - b.1).next_down(), (self.1 - b.0).next_up())
    }
    fn mul(self, b: Self) -> Self {
        let p = [self.0 * b.0, self.0 * b.1, self.1 * b.0, self.1 * b.1];
        if p.iter().any(|x| !x.is_finite()) {
            return Self(f64::NAN, f64::NAN);
        }
        Self(
            p.into_iter().fold(f64::INFINITY, f64::min).next_down(),
            p.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
        )
    }
    fn abs(self) -> Self {
        if self.0 >= 0. {
            self
        } else if self.1 <= 0. {
            Self(-self.1, -self.0)
        } else {
            Self(0., (-self.0).max(self.1))
        }
    }
    fn result(self) -> R {
        if self.0.is_finite() && self.1.is_finite() && self.0 >= 0. && self.1 >= self.0 {
            Ok([self.0, self.1])
        } else {
            Err("positive finite quantity could not be enclosed")
        }
    }
}
fn line(a: Vec3, b: Vec3) -> Iv {
    let mut s = Iv::pt(0.);
    for (a, b) in [(a.x, b.x), (a.y, b.y), (a.z, b.z)] {
        let d = Iv::pt(a).sub(Iv::pt(b)).abs();
        s = s.add(d.mul(d));
    }
    Iv(s.0.max(0.).sqrt().next_down().max(0.), s.1.sqrt().next_up())
}
// A wire frame accepted within kernel tolerance is not necessarily exactly
// orthonormal in binary64. Bound its in-plane stretch via the Gram matrix.
fn stretch(f: &tomo_geom::Plane) -> Iv {
    let dot = |a: Vec3, b: Vec3| {
        [(a.x, b.x), (a.y, b.y), (a.z, b.z)]
            .into_iter()
            .fold(Iv::pt(0.), |s, (x, y)| s.add(Iv::pt(x).mul(Iv::pt(y))))
    };
    let xx = dot(f.x_axis, f.x_axis);
    let yy = dot(f.y_axis, f.y_axis);
    let xy = dot(f.x_axis, f.y_axis).abs().1;
    Iv(
        (xx.0.min(yy.0) - xy)
            .next_down()
            .max(0.)
            .sqrt()
            .next_down()
            .max(0.),
        (xx.1.max(yy.1) + xy).next_up().sqrt().next_up(),
    )
}
pub(super) fn length(curve: &Curve3D) -> R {
    use std::f64::consts::TAU;
    let turn = Iv(TAU.next_down(), TAU.next_up());
    let q=match curve {
        Curve3D::Line {start,end} => line(*start,*end),
        Curve3D::Arc {frame,radius,angles} => Iv::pt(*radius).mul(Iv::pt(angles.max).sub(Iv::pt(angles.min)).abs()).mul(stretch(frame)),
        Curve3D::Circle {frame,radius} => Iv::pt(*radius).mul(turn).mul(stretch(frame)),
        Curve3D::Ellipse {frame,radius_x,radius_y} if radius_x==radius_y => Iv::pt(*radius_x).mul(turn).mul(stretch(frame)),
        // Positive-weight rational degree-one spans each traverse exactly
        // their straight chord once, irrespective of parameter speed.
        Curve3D::NurbsCurve {curve:c} if c.degree==1 && c.control_points.len()>=2 && c.knots.len()==c.control_points.len()+2
          && c.knots[0]==c.knots[1] && c.knots[c.knots.len()-2]==c.knots[c.knots.len()-1]
          && c.knots[1..c.knots.len()-1].windows(2).all(|w| w[1]>w[0])
          && c.control_points.iter().all(|p| p.weight.is_finite() && p.weight>0.) =>
          c.control_points.windows(2).fold(Iv::pt(0.),|s,w|s.add(line(w[0].pos,w[1].pos))),
        _ => return Err("no certified arc-length profile for this ellipse or NURBS; control polygon and sampled chords are not substituted")
    };
    q.result()
}

// Lowest actual horizontal contact faces of a validated straight-edged
// polyhedron, *not* its projected silhouette. Linear trims on planar faces
// attain their minimum Z at a vertex. Work relative to the placement's
// translation; no subtraction of large survey-space world coordinates.
pub(super) fn bottom(body: &BrepBodyV2) -> R {
    let p = body.placement.frame();
    let up = [p.x_axis.z, p.y_axis.z, p.normal.z];
    let iz = up
        .iter()
        .position(|v| v.abs() == 1.)
        .filter(|&j| up.iter().enumerate().all(|(i, v)| i == j || *v == 0.))
        .ok_or(
            "non-cardinal elevation component of placement has no certified contact-face predicate",
        )?;
    let z = |v: Vec3| [v.x, v.y, v.z][iz] * up[iz];
    if !body
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        || !body
            .coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return Err("contact-area proof requires a closed linear-trimmed planar polyhedron");
    }
    let min = body
        .vertices
        .iter()
        .map(|v| z(v.position))
        .reduce(f64::min)
        .ok_or("no material boundary vertices")?;
    let outer: std::collections::BTreeSet<_> = body
        .shells
        .iter()
        .filter(|s| s.kind == ShellKind::Outer)
        .flat_map(|s| &s.faces)
        .collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let world_xy = |v: Vec3| {
        let component = |a: f64, b: f64, c: f64| {
            Iv::pt(a)
                .mul(Iv::pt(v.x))
                .add(Iv::pt(b).mul(Iv::pt(v.y)))
                .add(Iv::pt(c).mul(Iv::pt(v.z)))
        };
        [
            component(p.x_axis.x, p.y_axis.x, p.normal.x),
            component(p.x_axis.y, p.y_axis.y, p.normal.y),
        ]
    };
    let mut total = Iv::pt(0.);
    let mut count = 0;
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err("face without a planar support");
        };
        if !outer.contains(&f.id)
            || z(frame.origin) != min
            || z(frame.x_axis) != 0.
            || z(frame.y_axis) != 0.
        {
            continue;
        }
        let a = world_xy(frame.x_axis);
        let b = world_xy(frame.y_axis);
        let jac = a[0].mul(b[1]).sub(a[1].mul(b[0])).abs();
        let outside = f.outer_loop.as_ref().ok_or("untrimmed bottom plane")?;
        let mut net = Iv::pt(0.);
        for (i, id) in std::iter::once(outside).chain(&f.inner_loops).enumerate() {
            let ring = loops.get(id).ok_or("missing bottom trim loop")?;
            let mut area = Iv::pt(0.);
            let mut origin = None;
            let mut last = None;
            for cid in &ring.coedges {
                let c = coedges.get(cid).ok_or("missing bottom coedge")?;
                let PCurve2D::Line { start, end, .. } = c.pcurve else {
                    return Err("unsupported bottom trim");
                };
                if last.is_some_and(|p| p != start) {
                    return Err("bottom trim not exactly connected");
                }
                let o = *origin.get_or_insert(start);
                let xy = |p: [f64; 2]| {
                    [
                        Iv::pt(p[0]).sub(Iv::pt(o[0])),
                        Iv::pt(p[1]).sub(Iv::pt(o[1])),
                    ]
                };
                let (a, b) = (xy(start), xy(end));
                area = area.add(a[0].mul(b[1]).sub(a[1].mul(b[0])));
                last = Some(end);
            }
            if last.is_none() || origin != last || !(area.0 > 0. || area.1 < 0.) {
                return Err("bottom loop is unclosed or has ambiguous signed area");
            }
            net = if i == 0 {
                area.abs()
            } else {
                net.sub(area.abs())
            };
        }
        if net.0 <= 0. {
            return Err("material contact area is not proved positive");
        }
        total = total.add(net.mul(Iv::pt(0.5)).mul(jac));
        count += 1;
    }
    if count == 0 {
        return Err("no horizontal trimmed material face proved at the lowest elevation");
    }
    total.result()
}
