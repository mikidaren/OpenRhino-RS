//! Perpendicular exact analytic circle sections of canonical capped primitives.
use super::*;
use std::f64::consts::{PI, TAU};
fn mul(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.mul(D::from_f64(b)?)?.to_f64()
}
fn sub(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.sub(D::from_f64(b)?)?.to_f64()
}
fn div(a: f64, b: f64) -> R<f64> {
    if b == 0. {
        return Err(bad("zero analytic divisor"));
    }
    let q = a / b;
    if mul(q, b)? == a {
        Ok(q)
    } else {
        Err(bad("nonrepresentable analytical section"))
    }
}
fn circle(
    b: &BrepBodyV2,
    p: Plane,
    r: f64,
    face: &Face,
    source_edges: Vec<EdgeId>,
) -> R<SectionResult> {
    let a = PI * r * r;
    if !a.is_finite() || a <= 0. || a > 1e8 {
        return Err(bad("analytical section area limit"));
    }
    let frame = Plane {
        origin: Vec3::new(0., 0., p.origin.z),
        ..p
    };
    Ok(result(
        b,
        p,
        vec![SectionLoop {
            segments: vec![SectionSegment {
                curve: Curve3D::Circle { frame, radius: r },
                domain: ParameterRange { min: 0., max: TAU },
                orientation: Orientation::Forward,
                face: face.id.clone(),
                source_edges,
            }],
            signed_area_m2: a,
            nesting_depth: 0,
        }],
        a,
    ))
}
pub(super) fn section(b: &BrepBodyV2, p: Plane, t: f64) -> R<Option<SectionResult>> {
    let Some(wall) = b.faces.iter().find(|f| {
        matches!(
            f.surface,
            Surface3D::Cylinder { .. } | Surface3D::Cone { .. } | Surface3D::Sphere { .. }
        )
    }) else {
        return Ok(None);
    };
    if p.normal != Vec3::unit_z() && p.normal != -Vec3::unit_z() {
        return Err(bad("analytic section requires perpendicular axis"));
    }
    if chart(p)?.axis_length_squared() != [1.; 3] {
        return Err(bad("analytic section requires exact unit chart"));
    }
    validate::validate(b, t)?;
    let z = p.origin.z;
    let check = |c: BrepBodyV2| {
        if b == &c {
            Ok(())
        } else {
            Err(bad(
                "requires complete canonical primitive topology and original analytical masters",
            ))
        }
    };
    let empty = || Ok(Some(result(b, p, vec![], 0.)));
    let interior = |lo: f64, hi: f64| -> R<bool> {
        let l = sub(z, lo)?;
        let h = sub(hi, z)?;
        if l < -t || h < -t {
            Ok(false)
        } else if l <= t || h <= t {
            Err(deg("analytic section meets cap or pole"))
        } else {
            Ok(true)
        }
    };
    let (r, owner, edges) = match wall.surface {
        Surface3D::Cylinder { radius, .. } => {
            let h = wall.domain.v.max;
            check(primitives::create_cylinder(
                b.id.clone(),
                b.placement,
                radius,
                h,
            )?)?;
            if !interior(0., h)? {
                return empty();
            }
            (
                radius,
                wall,
                b.edges
                    .iter()
                    .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
                    .map(|e| e.id.clone())
                    .collect(),
            )
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => {
            let h = apex_frame.origin.z;
            let r = b
                .edges
                .iter()
                .find_map(|e| match e.curve {
                    Curve3D::Circle { radius, .. } => Some(radius),
                    _ => None,
                })
                .ok_or_else(|| bad("cone base master missing"))?;
            check(primitives::create_cone(b.id.clone(), b.placement, r, h)?)?;
            if !interior(0., h)? {
                return empty();
            }
            let slope = div(r, h)?;
            if semi_angle.tan() != slope {
                return Err(bad("cone angle and authored slope differ"));
            }
            (
                mul(slope, sub(h, z)?)?,
                wall,
                b.edges
                    .iter()
                    .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
                    .map(|e| e.id.clone())
                    .collect(),
            )
        }
        Surface3D::Sphere { radius, .. } => {
            let full = primitives::create_sphere(b.id.clone(), b.placement, radius)?;
            let hemi = b != &full;
            if hemi {
                check(primitives::create_hemisphere(
                    b.id.clone(),
                    b.placement,
                    radius,
                )?)?;
            }
            if !interior(if hemi { 0. } else { -radius }, radius)? {
                return empty();
            }
            if z.abs() <= t {
                return Err(deg("equator coincident with authored trim"));
            }
            let rr = sub(mul(radius, radius)?, mul(z, z)?)?;
            let r = rr.sqrt();
            if mul(r, r)? != rr {
                return Err(bad("sphere section radius not exactly representable"));
            }
            let owner = b
                .faces
                .iter()
                .find(|f| {
                    matches!(f.surface, Surface3D::Sphere { .. })
                        && if z > 0. {
                            f.domain.v.min == 0.
                        } else {
                            f.domain.v.max == 0.
                        }
                })
                .ok_or_else(|| bad("sphere latitude owner missing"))?;
            (r, owner, vec![])
        }
        _ => return Err(bad("unknown analytic primitive")),
    };
    Ok(Some(circle(b, p, r, owner, edges)?))
}
/// Natural single-span unit-weight rectangular roof, exact dyadic isoparameter cut.
pub(super) fn roof(b: &BrepBodyV2, p: Plane, t: f64) -> R<Option<SectionResult>> {
    let Some((face, s)) = b.faces.iter().find_map(|f| match &f.surface {
        Surface3D::NurbsSurface { surface } => Some((f, surface)),
        _ => None,
    }) else {
        return Ok(None);
    };
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (2, 2, 3, 3)
        || s.knots_u != [0., 0., 0., 1., 1., 1.]
        || s.knots_v != [0., 0., 0., 1., 1., 1.]
        || s.control_points.len() != 9
    {
        return Err(bad("roof requires a single-span biquadratic height graph"));
    }
    let w = s.control_points[6].pos.x;
    let d = s.control_points[2].pos.y;
    let wx = mul(w, 0.5)?;
    let dy = mul(d, 0.5)?;
    if w <= t || d <= t {
        return Err(bad("roof has invalid footprint"));
    }
    for i in 0..3 {
        for j in 0..3 {
            let c = &s.control_points[i * 3 + j];
            if c.weight != 1.
                || c.pos.x != [0., wx, w][i]
                || c.pos.y != [0., dy, d][j]
                || !c.pos.z.is_finite()
                || c.pos.z <= t
            {
                return Err(bad(
                    "roof requires exact affine XY grid, positive unit-weight heights",
                ));
            }
        }
    }
    if *b != sweep_extrude::create_heightfield_solid(b.id.clone(), b.placement.frame(), w, d, s, t)?
    {
        return Err(bad("roof requires exact complete canonical graph topology"));
    }
    if p.normal.z != 0. {
        return super::tilted_roof::section(b, p, t, face, s, w, d).map(Some);
    }
    if p.x_axis != Vec3::unit_x() || p.y_axis != Vec3::unit_z() || p.normal != -Vec3::unit_y() {
        return Err(bad("roof requires exact XZ chart"));
    }
    let y = p.origin.y;
    if y < -t || sub(y, d)? > t {
        return Ok(Some(result(b, p, vec![], 0.)));
    }
    if y <= t || sub(d, y)? <= t {
        return Err(deg("roof section coincident with an eave"));
    }
    let v = div(y, d)?;
    let one = sub(1., v)?;
    let lerp = |a: f64, b: f64| {
        D::from_f64(mul(a, one)?)?
            .add(D::from_f64(mul(b, v)?)?)?
            .to_f64()
    };
    let mut zs = [0.; 3];
    for (i, z) in zs.iter_mut().enumerate() {
        let a = s.control_points[i * 3].pos.z;
        let b = s.control_points[i * 3 + 1].pos.z;
        let c = s.control_points[i * 3 + 2].pos.z;
        *z = lerp(lerp(a, b)?, lerp(b, c)?)?;
    }
    let curve = crate::NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        zs.iter()
            .zip([0., wx, w])
            .map(|(&z, x)| crate::ControlPoint::unweighted(Vec3::new(x, y, z)))
            .collect(),
        false,
    )?;
    let own = |normal: Vec3| {
        b.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if if f.orientation==Orientation::Forward{frame.normal==normal}else{frame.normal== -normal})).ok_or_else(||bad("roof planar owner missing"))
    };
    let floor = own(-Vec3::unit_z())?;
    let right = own(Vec3::unit_x())?;
    let left = own(-Vec3::unit_x())?;
    let endpoints = [
        Vec3::new(0., y, 0.),
        Vec3::new(w, y, 0.),
        Vec3::new(w, y, zs[2]),
        Vec3::new(0., y, zs[0]),
    ];
    // Actual source line or NURBS eave owner IDs of both endpoints, recovered by
    // checking the face coedge's actual endpoint or exact line-plane intersection.
    // Canonical graph is fully certified above; endpoints on owner shared masters
    // are tracked via adjacent face identity, not fabricated identifiers.
    let common = |a: &Face, c: &Face| -> R<EdgeId> {
        let edges = |f: &Face| -> R<BTreeSet<EdgeId>> {
            let l = f
                .outer_loop
                .as_ref()
                .ok_or_else(|| bad("roof face loop missing"))?;
            let l = b
                .loops
                .iter()
                .find(|r| &r.id == l)
                .ok_or_else(|| bad("roof face loop missing"))?;
            l.coedges
                .iter()
                .map(|id| {
                    b.coedges
                        .iter()
                        .find(|e| &e.id == id)
                        .map(|c| c.edge.clone())
                        .ok_or_else(|| bad("roof face coedge missing"))
                })
                .collect()
        };
        let ae = edges(a)?;
        let ce = edges(c)?;
        let e: Vec<_> = ae.intersection(&ce).cloned().collect();
        if e.len() != 1 {
            return Err(bad("ambiguous roof endpoint ancestry"));
        }
        Ok(e[0].clone())
    };
    let faces = [floor, right, face, left];
    let mut segments = vec![];
    for i in 0..4 {
        segments.push(SectionSegment {
            curve: if i == 2 {
                Curve3D::NurbsCurve {
                    curve: curve.clone(),
                }
            } else {
                Curve3D::Line {
                    start: endpoints[i],
                    end: endpoints[(i + 1) % 4],
                }
            },
            domain: UNIT,
            orientation: if i == 2 {
                Orientation::Reversed
            } else {
                Orientation::Forward
            },
            face: faces[i].id.clone(),
            source_edges: vec![
                common(faces[(i + 3) % 4], faces[i])?,
                common(faces[i], faces[(i + 1) % 4])?,
            ],
        });
    }
    let sum = D::from_f64(zs[0])?
        .add(D::from_f64(zs[1])?)?
        .add(D::from_f64(zs[2])?)?;
    let area = sum.mul(D::from_f64(w)?)?.to_f64()? / 3.;
    if !area.is_finite() || area <= 0. || area > 1e8 {
        return Err(bad("roof section area budget"));
    }
    Ok(Some(result(
        b,
        p,
        vec![SectionLoop {
            segments,
            signed_area_m2: area,
            nesting_depth: 0,
        }],
        area,
    )))
}
