//! Exact validation subproof; extracted without geometric changes.
use super::*;

pub(super) fn aerr(f: &Face, s: &str) -> BrepV2Error {
    geom(TopologyId::Face(f.id.clone()), s)
}
fn angle_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 32. * f64::EPSILON * TAU
}
fn direction(fr: Plane, t: f64) -> Vec3 {
    fr.x_axis * t.cos() + fr.y_axis * t.sin()
}
// A lifted iso-trim is an affine segment or C + A cos(w*s) + B sin(w*s),
// s in [0,1]. Comparing coefficients bounds the *whole* edge, unlike a
// sampled midpoint check which would accept aliased turns or wrong trims.
pub(super) enum Trace {
    Segment(Vec3, Vec3),
    Harmonic { c: Vec3, a: Vec3, b: Vec3, w: f64 },
}
pub(super) fn harmonic(o: Vec3, x: Vec3, y: Vec3, from: f64, to: f64) -> Trace {
    let (s, c) = from.sin_cos();
    Trace::Harmonic {
        c: o,
        a: x * c + y * s,
        b: (-x * s + y * c) * (to - from).signum(),
        w: (to - from).abs(),
    }
}
pub(super) fn trace_edge(e: &Edge, o: Orientation, t: f64) -> Check<Trace> {
    trace_curve(&e.curve, e.domain, o, t, &e.id)
}
pub(super) fn trace_curve(
    curve: &Curve3D,
    domain: ParameterRange,
    o: Orientation,
    t: f64,
    edge_id: &EdgeId,
) -> Check<Trace> {
    let err = |r| geom(TopologyId::Edge(edge_id.clone()), r);
    let (mut s, mut z) = (domain.min, domain.max);
    if !range(domain) {
        return Err(err("nonincreasing or nonfinite 3D curve domain"));
    }
    if o == Orientation::Reversed {
        std::mem::swap(&mut s, &mut z);
    }
    match curve {
        Curve3D::Line { start, end } => {
            if !finite(*start) || !finite(*end) {
                return Err(err("nonfinite line"));
            }
            let (a, b) = (start.lerp(*end, s), start.lerp(*end, z));
            if !finite(a) || !finite(b) || !(a.distance(b) > t && a.distance(b).is_finite()) {
                return Err(err("degenerate or nonfinite trimmed line"));
            }
            Ok(Trace::Segment(a, b))
        }
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            if let Curve3D::Arc { angles, .. } = curve {
                if !range(*angles) || s.min(z) < angles.min || s.max(z) > angles.max {
                    return Err(err("trim outside arc domain"));
                }
            }
            if RigidPlacement::try_from(*frame).is_err()
                || !radius.is_finite()
                || *radius <= t
                || (s - z).abs() > TAU + 32. * f64::EPSILON * TAU
            {
                return Err(err("invalid circular curve"));
            }
            Ok(harmonic(
                frame.origin,
                frame.x_axis * *radius,
                frame.y_axis * *radius,
                s,
                z,
            ))
        }
        _ => Err(unsupported("cannot bound this 3D curve/trim pair")),
    }
}
impl Trace {
    pub(super) fn shifted(self, d: Vec3) -> Self {
        match self {
            Self::Segment(x, y) => Self::Segment(x + d, y + d),
            Self::Harmonic { c, a, b, w } => Self::Harmonic { c: c + d, a, b, w },
        }
    }
    pub(super) fn ends(&self) -> (Vec3, Vec3) {
        match *self {
            Self::Segment(a, b) => (a, b),
            Self::Harmonic { c, a, b, w } => (c + a, c + a * w.cos() + b * w.sin()),
        }
    }
    pub(super) fn matches(&self, other: &Self, t: f64) -> bool {
        match (self, other) {
            (Self::Segment(a, b), Self::Segment(c, d)) => fits(*a, *c, t) && fits(*b, *d, t),
            (
                Self::Harmonic { c, a, b, w },
                Self::Harmonic {
                    c: d,
                    a: e,
                    b: f,
                    w: g,
                },
            ) => {
                // Differential phase term bounded via |sin x - sin y| <= |x-y|.
                c.distance(*d)
                    + a.distance(*e)
                    + b.distance(*f)
                    + (w - g).abs() * (e.length() + f.length())
                    <= t
            }
            _ => false,
        }
    }
}
pub(super) fn check_edges(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    check_edges_except(b, a, t, None)
}
pub(super) fn check_edges_except(b: &BrepBodyV2, a: &Links, t: f64, curved: Option<usize>) -> Check<()> {
    for v in &b.vertices {
        if !finite(v.position) {
            return Err(geom(TopologyId::Vertex(v.id.clone()), "nonfinite vertex"));
        }
    }
    for (i, e) in b.edges.iter().enumerate() {
        if curved == Some(i) {
            continue;
        }
        let trace = trace_edge(e, Orientation::Forward, t)?;
        let (s, z) = trace.ends();
        let (x, y) = a.ends[i];
        if !fits(s, b.vertices[x].position, t) || !fits(z, b.vertices[y].position, t) {
            return Err(geom(
                TopologyId::Edge(e.id.clone()),
                "3D curve endpoints disagree with vertices",
            ));
        }
        if x == y && !matches!(trace,Trace::Harmonic{w,..} if angle_eq(w,TAU)) {
            return Err(geom(
                TopologyId::Edge(e.id.clone()),
                "collapsed curve is not periodic",
            ));
        }
    }
    Ok(())
}
// A full disk is exactly one circle, including its pcurve traversal sense.
fn disk(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let fr = checked_plane(f)?;
    let err = |m| aerr(f, m);
    let [ri] = a.face_rings[i].as_slice() else {
        return Err(unsupported("non-disk cap"));
    };
    let [ci] = a.rings[*ri].as_slice() else {
        return Err(unsupported("non-circular or segmented cap"));
    };
    let c = &b.coedges[*ci];
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = c.pcurve
    else {
        return Err(unsupported("disk lacks circular UV trim"));
    };
    if !range(angles)
        || !angle_eq(angles.max - angles.min, TAU)
        || !radius.is_finite()
        || radius <= t
        || reversed != (f.orientation == Orientation::Reversed)
        || ![center[0] - radius, center[0] + radius]
            .iter()
            .all(|&x| in_d(x, f.domain.u, t))
        || ![center[1] - radius, center[1] + radius]
            .iter()
            .all(|&x| in_d(x, f.domain.v, t))
    {
        return Err(err("invalid full disk trim/domain/winding"));
    }
    let (s, z) = if reversed {
        (angles.max, angles.min)
    } else {
        (angles.min, angles.max)
    };
    let trace = harmonic(
        frame_p(fr, center),
        fr.x_axis * radius,
        fr.y_axis * radius,
        s,
        z,
    );
    if !trace.matches(&trace_edge(&b.edges[a.edge_of[*ci]], c.orientation, t)?, t) {
        return Err(err("disk and circular trim disagree in 3D"));
    }
    Ok(())
}
fn analytic_frame(f: &Face, t: f64) -> Check<Plane> {
    let good = |x: f64| x > t && x.is_finite();
    let fr = match f.surface {
        Surface3D::Cylinder { frame, radius } | Surface3D::Sphere { frame, radius }
            if good(radius) =>
        {
            frame
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } if semi_angle > 0. && semi_angle < FRAC_PI_2 => apex_frame,
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } if good(minor_radius) && good(major_radius - minor_radius) => frame,
        _ => return Err(aerr(f, "invalid analytic surface parameters")),
    };
    RigidPlacement::try_from(fr).map_err(|_| aerr(f, "invalid analytic surface frame"))?;
    Ok(fr)
}
// Certify a full rectangle in an analytic support's parameter plane. Allow
// only the documented natural boundaries: collapsed cone apex, sphere pole
// and the identified longitude seam on a spherical cap. Other trim domains
// cannot inherit the primitive's full analytic volume.
// A single bounded analytic face, never a closed cylinder or a periodic seam.
pub(in crate::brep::v2) fn finite_open_cylinder(b: &BrepBodyV2) -> bool {
    let ([s], [f]) = (b.shells.as_slice(), b.faces.as_slice()) else {
        return false;
    };
    let a = [
        0.,
        FRAC_PI_2,
        std::f64::consts::PI,
        std::f64::consts::PI + FRAC_PI_2,
        TAU,
    ];
    let (Some(lo), Some(hi)) = (
        a.iter().position(|&x| x == f.domain.u.min),
        a.iter().position(|&x| x == f.domain.u.max),
    ) else {
        return false;
    };
    s.kind == ShellKind::Open
        && matches!(f.surface, Surface3D::Cylinder { .. })
        && hi > lo
        && hi - lo <= 2
        && b.vertices.len() == 4
        && b.edges.len() == 4
        && b.coedges.len() == 4
        && b.loops.len() == 1
        && f.inner_loops.is_empty() && b.coedges.iter().all(|c| {
        c.twin.is_none()
            && matches!(c.pcurve, PCurve2D::Line{domain, ..} if domain.min==0. && domain.max==1.)
    })
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count()
            == 2
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
            .count()
            == 2
}
pub(super) fn curved_patch(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let fr = analytic_frame(f, t)?;
    let err = |m| aerr(f, m);
    let [ri] = a.face_rings[i].as_slice() else {
        return Err(unsupported(
            "analytic face has no explicit rectangular/disk trim or has holes",
        ));
    };
    if f.orientation != Orientation::Forward {
        return Err(unsupported("reversed analytic patch"));
    }
    let (lo, hi) = (f.domain.u.min, f.domain.u.max);
    let (v0, v1) = (f.domain.v.min, f.domain.v.max);
    if !angle_eq(hi - lo, TAU) && !finite_open_cylinder(b) {
        return Err(unsupported("incomplete analytic surface revolution"));
    }
    let std = [[lo, v0], [hi, v0], [hi, v1], [lo, v1]];
    let mut expected = vec![0, 1, 2, 3];
    match f.surface {
        Surface3D::Sphere { .. } => {
            if angle_eq(v0, 0.) && angle_eq(v1, FRAC_PI_2) {
                expected = vec![0]
            } else if angle_eq(v0, -FRAC_PI_2) && angle_eq(v1, 0.) {
                expected = vec![2]
            } else {
                return Err(unsupported(
                    "only hemispherical explicit trims are certified",
                ));
            }
        }
        Surface3D::Cone { .. } => {
            if v0 < 0. || v1 - v0 <= t {
                return Err(unsupported("noncanonical cone trim or degenerate height"));
            }
            if v0 == 0. {
                expected = vec![1, 2, 3]
            }
        }
        Surface3D::Torus { .. }
            if !angle_eq(v1 - v0, TAU)
                && !((v0 == 0. && v1 == FRAC_PI_2) || (v0 == -FRAC_PI_2 && v1 == 0.)) =>
        {
            return Err(unsupported("incomplete toroidal revolution"))
        }
        _ => {}
    }
    let mut sides = vec![];
    for &ci in &a.rings[*ri] {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear trim in analytic surface UV"));
        };
        if !range(domain) {
            return Err(err("invalid UV parameter interval"));
        }
        // Requiring the actual UV intervals to agree avoids using a length
        // tolerance in angular space or accepting a shrunken/full-turn trim.
        let side = (0..4)
            .find(|&k| p == std[k] && q == std[(k + 1) % 4])
            .ok_or_else(|| err("trim is not a directed full domain side"))?;
        sides.push(side);
        let u = p[0];
        let v = p[1];
        let dir = direction(fr, u);
        let lift = if side % 2 == 0 {
            let (center, rad) = match f.surface {
                Surface3D::Cylinder { radius, .. } => (fr.origin + fr.normal * v, radius),
                Surface3D::Cone { semi_angle, .. } => {
                    (fr.origin + fr.normal * v, v * semi_angle.tan())
                }
                Surface3D::Sphere { radius, .. } => {
                    (fr.origin + fr.normal * (radius * v.sin()), radius * v.cos())
                }
                Surface3D::Torus {
                    major_radius,
                    minor_radius,
                    ..
                } => (
                    fr.origin + fr.normal * (minor_radius * v.sin()),
                    major_radius + minor_radius * v.cos(),
                ),
                _ => return Err(unsupported("nonanalytic trim")),
            };
            harmonic(center, fr.x_axis * rad, fr.y_axis * rad, u, q[0])
        } else {
            match f.surface {
                Surface3D::Cylinder { radius, .. } => Trace::Segment(
                    fr.origin + dir * radius + fr.normal * v,
                    fr.origin + dir * radius + fr.normal * q[1],
                ),
                Surface3D::Cone { semi_angle, .. } => {
                    let step = fr.normal + dir * semi_angle.tan();
                    Trace::Segment(fr.origin + step * v, fr.origin + step * q[1])
                }
                Surface3D::Torus {
                    major_radius,
                    minor_radius,
                    ..
                } => harmonic(
                    fr.origin + dir * major_radius,
                    dir * minor_radius,
                    fr.normal * minor_radius,
                    v,
                    q[1],
                ),
                _ => return Err(unsupported("unsupported analytic meridian")),
            }
        };
        if !lift.matches(&trace_edge(&b.edges[a.edge_of[ci]], c.orientation, t)?, t) {
            return Err(err(
                "lifted analytic trim does not match 3D edge on its full interval",
            ));
        }
    }
    if sides.len() != expected.len()
        || !(0..sides.len()).any(|offset| {
            (0..sides.len()).all(|k| sides[(k + offset) % sides.len()] == expected[k])
        })
    {
        return Err(err("missing, repeated or out-of-order support boundary"));
    }
    Ok(())
}
// Natural closed supports have no physical boundary. Do not invent a
// seam or poles solely to make a polygonal Euler count look like a solid.
fn natural_closed(f: &Face, t: f64) -> Check<()> {
    if f.orientation != Orientation::Forward {
        return Err(aerr(f, "inward boundaryless outer shell"));
    }
    let _ = analytic_frame(f, t)?;
    let d = f.domain;
    if d.u.min != 0. || d.u.max != TAU {
        return Err(unsupported("incomplete natural longitude domain"));
    }
    let volume = match f.surface {
        Surface3D::Sphere { radius, .. } if d.v.min == -FRAC_PI_2 && d.v.max == FRAC_PI_2 => {
            4. * PI * radius.powi(3) / 3.
        }
        Surface3D::Torus {
            major_radius,
            minor_radius,
            ..
        } if d.v.min == 0. && d.v.max == TAU => 2. * PI * PI * major_radius * minor_radius.powi(2),
        _ => {
            return Err(unsupported(
                "only full sphere or regular ring torus may omit every boundary",
            ))
        }
    };
    if volume.is_finite() && volume > t.powi(3) {
        Ok(())
    } else {
        Err(aerr(f, "nonfinite or sub-tolerance volume"))
    }
}
// Call after validation when used outside this module. Shape extraction
// alone does not certify the topology, which solid_analytic checks below.
pub(in crate::brep::v2) fn hemisphere_support(b: &BrepBodyV2) -> Option<(&Face, &Face, Plane, f64)> {
    let ([shell], [a, b]) = (b.shells.as_slice(), b.faces.as_slice()) else {
        return None;
    };
    if shell.kind != ShellKind::Outer {
        return None;
    }
    let (f, cap) = if matches!(a.surface, Surface3D::Sphere { .. }) {
        (a, b)
    } else {
        (b, a)
    };
    let Surface3D::Sphere { frame, radius } = f.surface else {
        return None;
    };
    let Surface3D::Plane { frame: disk } = cap.surface else {
        return None;
    };
    let periodic = ParameterRange { min: 0., max: TAU };
    let north = ParameterRange {
        min: 0.,
        max: FRAC_PI_2,
    };
    let disk_extent = ParameterRange {
        min: -radius,
        max: radius,
    };
    (frame == disk
        && f.orientation == Orientation::Forward
        && cap.orientation == Orientation::Reversed
        && f.domain.u == periodic
        && f.domain.v == north
        && cap.domain.u == disk_extent
        && cap.domain.v == disk_extent)
        .then_some((f, cap, frame, radius))
}

fn exact_equator_anchor(frame: Plane, radius: f64, point: Vec3) -> bool {
    let v = frame.x_axis;
    let o = frame.origin;
    [
        (o.x, v.x, point.x),
        (o.y, v.y, point.y),
        (o.z, v.z, point.z),
    ]
    .into_iter()
    .all(|(base, axis, end)| {
        let d = axis * radius;
        let sum = base + d;
        // Exact binary addition of the offset, plus a fused check that
        // the radial product itself had no hidden rounding residual.
        let bv = sum - base;
        sum.is_finite()
            && sum == end
            && axis.mul_add(radius, -d) == 0.
            && (base - (sum - bv)) + (d - bv) == 0.
    })
}

pub(super) fn solid_analytic(b: &BrepBodyV2, a: &Links, fs: &[usize], t: f64) -> Check<()> {
    if let [i] = fs {
        if a.face_rings[*i].is_empty() {
            return natural_closed(&b.faces[*i], t);
        }
    }
    let mut cylinder = vec![];
    let mut cone = vec![];
    let mut sphere = vec![];
    let mut torus = vec![];
    let mut planes = vec![];
    for &i in fs {
        match b.faces[i].surface {
            Surface3D::Plane { .. } => {
                disk(b, a, i, t)?;
                planes.push(i);
                continue;
            }
            Surface3D::Cylinder { .. } => cylinder.push(i),
            Surface3D::Cone { .. } => cone.push(i),
            Surface3D::Sphere { .. } => sphere.push(i),
            Surface3D::Torus { .. } => torus.push(i),
            _ => {
                return Err(unsupported(
                    "freeform shell intersection/volume certificate",
                ))
            }
        };
        curved_patch(b, a, i, t)?;
    }
    if super::super::fillet::edge_chamfer::has_frustum(b) {
        let profile = super::super::fillet::edge_chamfer::axial_profile(b, t)?;
        let v = profile.properties(b)?.volume;
        return if v > t.powi(3) {
            Ok(())
        } else {
            Err(unsupported("sub-tolerance frustum chain"))
        };
    }
    // For these connected, manifold templates the curved trims exhaust the
    // physical boundaries; the checked planar disks are exactly their caps.
    let volume = match (
        cylinder.as_slice(),
        cone.as_slice(),
        sphere.as_slice(),
        torus.as_slice(),
        planes.len(),
    ) {
        ([i], [], [], [], 2) => {
            let f = &b.faces[*i];
            let Surface3D::Cylinder { radius, .. } = f.surface else {
                unreachable!()
            };
            PI * radius * radius * (f.domain.v.max - f.domain.v.min)
        }
        ([], [i], [], [], 1) => {
            let f = &b.faces[*i];
            let Surface3D::Cone { semi_angle, .. } = f.surface else {
                unreachable!()
            };
            let h = f.domain.v.max;
            PI * (h * semi_angle.tan()).powi(2) * h / 3.
        }
        ([], [], [i], [], 1) => {
            let f = &b.faces[*i];
            let (_, cap, frame, radius) = hemisphere_support(b).ok_or_else(|| {
                aerr(
                    f,
                    "expected a complete north hemisphere with an outward equatorial disk",
                )
            })?;
            let first = a.rings[a.face_rings[*i][0]][0];
            let last = a.rings[a.face_rings[planes[0]][0]][0];
            let equator = &b.edges[a.edge_of[first]];
            let full = ParameterRange { min: 0., max: TAU };
            if a.edge_of[first] != a.edge_of[last]
                || equator.start != equator.end
                || !exact_equator_anchor(
                    frame,
                    radius,
                    b.vertices[a.ends[a.edge_of[first]].0].position,
                )
                || equator.domain != full
                || equator.curve != (Curve3D::Circle { frame, radius })
                || b.coedges[first].pcurve
                    != (PCurve2D::Line {
                        start: [0., 0.],
                        end: [TAU, 0.],
                        domain: ParameterRange { min: 0., max: 1. },
                    })
                || b.coedges[last].pcurve
                    != (PCurve2D::Arc {
                        center: [0., 0.],
                        radius,
                        angles: full,
                        reversed: true,
                    })
            {
                return Err(aerr(
                    cap,
                    "disk and hemisphere must use the same exact directed equator",
                ));
            }
            (2. * PI / 3.) * radius * radius * radius
        }
        ([], [], [i, j], [], 0) => {
            let f = &b.faces[*i];
            let g = &b.faces[*j];
            let Surface3D::Sphere { frame, radius } = f.surface else {
                unreachable!()
            };
            let Surface3D::Sphere {
                frame: other,
                radius: r,
            } = g.surface
            else {
                unreachable!()
            };
            let pole =
                |fr: Plane, face: &Face| fr.normal * if face.domain.v.max > 0. { 1. } else { -1. };
            if frame.origin.distance(other.origin)
                + (radius - r).abs()
                + (pole(frame, f) + pole(other, g)).length() * radius
                > t
            {
                return Err(aerr(
                    f,
                    "hemispheres do not describe opposite halves of one sphere",
                ));
            }
            4. * PI * radius.powi(3) / 3.
        }
        ([_], [], [], [_] | [_, _], 2) => super::super::fillet::round_band::support(b)
            .ok_or_else(|| unsupported("unproven tangent rolling band"))?
            .volume(),
        ([], [], [], [i], 0)
            if angle_eq(b.faces[*i].domain.v.max - b.faces[*i].domain.v.min, TAU) =>
        {
            let Surface3D::Torus {
                major_radius,
                minor_radius,
                ..
            } = b.faces[*i].surface
            else {
                unreachable!()
            };
            2. * PI * PI * major_radius * minor_radius.powi(2)
        }
        _ => return Err(unsupported("unproven combination of analytic patches")),
    };
    if volume.is_finite() && volume > t.powi(3) {
        Ok(())
    } else {
        Err(geom(
            TopologyId::Body(b.id.clone()),
            "nonpositive, unrepresentable or sub-tolerance shell volume",
        ))
    }
}
