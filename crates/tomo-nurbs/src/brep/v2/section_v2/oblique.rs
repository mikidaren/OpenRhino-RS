//! Certified whole-conic oblique sections. Exact rational quadratic masters,
//! no approximate orthonormal frame and no tessellated section.
use super::*;
use std::f64::consts::PI;
fn add(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.add(D::from_f64(b)?)?.to_f64()
}
fn mul(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.mul(D::from_f64(b)?)?.to_f64()
}
fn div(a: f64, b: f64) -> R<f64> {
    let q = a / b;
    if b == 0. || !q.is_finite() || mul(q, b)? != a {
        Err(bad("nonrepresentable oblique conic ratio"))
    } else {
        Ok(q)
    }
}
fn sqrt(a: f64) -> R<f64> {
    let q = a.sqrt();
    if !q.is_finite() || mul(q, q)? != a {
        Err(bad("nonrepresentable oblique conic radius"))
    } else {
        Ok(q)
    }
}
fn plus(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}
fn scale(a: Vec3, b: f64) -> R<Vec3> {
    Ok(Vec3::new(mul(a.x, b)?, mul(a.y, b)?, mul(a.z, b)?))
}
fn dot(a: Vec3, b: Vec3) -> R<f64> {
    add(add(mul(a.x, b.x)?, mul(a.y, b.y)?)?, mul(a.z, b.z)?)
}
fn curve(
    points: [Vec3; 3],
    weights: [f64; 3],
    face: &Face,
    edges: Vec<EdgeId>,
) -> R<SectionSegment> {
    let c = crate::NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        points
            .into_iter()
            .zip(weights)
            .map(|(p, w)| crate::ControlPoint::new(p, w))
            .collect(),
        false,
    )?;
    Ok(SectionSegment {
        curve: Curve3D::NurbsCurve { curve: c },
        domain: UNIT,
        orientation: Orientation::Forward,
        face: face.id.clone(),
        source_edges: edges,
    })
}
fn checked_result(
    b: &BrepBodyV2,
    p: Plane,
    segments: Vec<SectionSegment>,
    area: f64,
    conic: Option<AffineSectionConic>,
) -> R<SectionResult> {
    if !area.is_finite() || area <= 0. || area > 1e8 {
        return Err(bad("oblique section area limit"));
    }
    let c = chart(p)?;
    for seg in &segments {
        if let Curve3D::NurbsCurve { curve } = &seg.curve {
            for cp in &curve.control_points {
                if c.project_point(cp.pos)?[2] != 0. {
                    return Err(bad("oblique curve control is not exactly on cut plane"));
                }
            }
        }
    }
    let mut out = result(
        b,
        p,
        vec![SectionLoop {
            segments,
            signed_area_m2: area,
            nesting_depth: 0,
        }],
        area,
    );
    out.affine_conic = conic;
    Ok(out)
}
fn affine(
    b: &BrepBodyV2,
    p: Plane,
    c: Vec3,
    a: Vec3,
    v: Vec3,
    face: &Face,
    seam: Vec<EdgeId>,
) -> R<SectionResult> {
    let dirs = [a, v, -a, -v];
    let mut segs = vec![];
    for i in 0..4 {
        let x = dirs[i];
        let y = dirs[(i + 1) % 4];
        segs.push(curve(
            [plus(c, x)?, plus(plus(c, x)?, y)?, plus(c, y)?],
            [1., 1., 2.],
            face,
            if i == 0 || i == 3 {
                seam.clone()
            } else {
                vec![]
            },
        )?);
    }
    let area = PI * a.cross(v).length();
    checked_result(
        b,
        p,
        segs,
        area,
        Some(AffineSectionConic {
            center: c,
            cosine: a,
            sine: v,
        }),
    )
}
// A strict whole-conic depth interval. Near-cap/tangent/partial cuts refuse.
fn interior(z: f64, az: f64, bz: f64, lo: f64, hi: f64, t: f64) -> R<bool> {
    let q = add(mul(az, az)?, mul(bz, bz)?)?;
    let l = add(z, -lo)?;
    let h = add(hi, -z)?;
    let far = |d: f64| -> R<bool> {
        let x = (d - t).next_down();
        Ok(x > 0. && (x * x).next_down() > q)
    };
    if far(l)? && far(h)? {
        Ok(true)
    } else if far(-l)? || far(-h)? {
        Ok(false)
    } else {
        Err(deg("oblique conic meets cap, pole, or equator"))
    }
}
pub(super) fn section(b: &BrepBodyV2, p: Plane, t: f64) -> R<Option<SectionResult>> {
    if p.normal == Vec3::unit_z() || p.normal == -Vec3::unit_z() {
        return Ok(None);
    }
    let Some(wall) = b.faces.iter().find(|f| {
        matches!(
            f.surface,
            Surface3D::Cylinder { .. } | Surface3D::Cone { .. } | Surface3D::Sphere { .. }
        )
    }) else {
        return Ok(None);
    };
    validate::validate(b, t)?;
    let n = p.normal;
    let empty = || Ok(Some(result(b, p, vec![], 0.)));
    let equal = |v: BrepBodyV2| {
        if b == &v {
            Ok(())
        } else {
            Err(bad("oblique conic requires canonical source topology"))
        }
    };
    match wall.surface {
        Surface3D::Cylinder { radius: r, .. } => {
            let h = wall.domain.v.max;
            equal(primitives::create_cylinder(
                b.id.clone(),
                b.placement,
                r,
                h,
            )?)?;
            if n.z == 0. {
                return Err(bad("oblique cylinder requires transverse plane"));
            }
            let z = div(dot(n, p.origin)?, n.z)?;
            let a = Vec3::new(r, 0., div(mul(-n.x, r)?, n.z)?);
            let v = Vec3::new(
                0.,
                r * n.z.signum(),
                div(mul(-n.y, r * n.z.signum())?, n.z)?,
            );
            if !interior(z, a.z, v.z, 0., h, t)? {
                return empty();
            }
            let seam = b
                .edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
                .map(|e| e.id.clone())
                .collect();
            Ok(Some(affine(b, p, Vec3::new(0., 0., z), a, v, wall, seam)?))
        }
        Surface3D::Sphere { radius: r, .. } => {
            let full = primitives::create_sphere(b.id.clone(), b.placement, r)?;
            let hemi = b != &full;
            if hemi {
                equal(primitives::create_hemisphere(b.id.clone(), b.placement, r)?)?
            }
            let n2 = dot(n, n)?;
            let k = div(dot(n, p.origin)?, n2)?;
            let c = scale(n, k)?;
            let rr = add(mul(r, r)?, -dot(c, c)?)?;
            if rr < 0. {
                return empty();
            }
            if rr == 0. {
                return Err(deg("sphere tangent"));
            }
            let rad = sqrt(rr)?;
            let a = scale(p.x_axis, div(rad, sqrt(dot(p.x_axis, p.x_axis)?)?)?)?;
            let v = scale(p.y_axis, div(rad, sqrt(dot(p.y_axis, p.y_axis)?)?)?)?;
            let top = c.z > 0.;
            if hemi && !top {
                return Err(bad("oblique hemisphere cut not proven inside upper trim"));
            }
            if !interior(
                c.z,
                a.z,
                v.z,
                if top { 0. } else { -r },
                if top { r } else { 0. },
                t,
            )? {
                return Err(bad("oblique sphere intersects authored equator"));
            }
            let owner = b
                .faces
                .iter()
                .find(|f| {
                    matches!(f.surface, Surface3D::Sphere { .. })
                        && (if top {
                            f.domain.v.min == 0.
                        } else {
                            f.domain.v.max == 0.
                        })
                })
                .ok_or_else(|| bad("sphere owner"))?;
            Ok(Some(affine(b, p, c, a, v, owner, vec![])?))
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => {
            let h = apex_frame.origin.z;
            let r = b
                .edges
                .iter()
                .find_map(|e| {
                    if let Curve3D::Circle { radius, .. } = e.curve {
                        Some(radius)
                    } else {
                        None
                    }
                })
                .ok_or_else(|| bad("cone base master missing"))?;
            equal(primitives::create_cone(b.id.clone(), b.placement, r, h)?)?;
            if n.z == 0. {
                return Err(bad("oblique cone transverse plane required"));
            }
            let k = div(r, h)?;
            if semi_angle.tan() != k {
                return Err(bad("cone certified slope mismatch"));
            }
            let z = div(dot(n, p.origin)?, n.z)?;
            let sx = div(-n.x, n.z)?;
            let sy = div(-n.y, n.z)?;
            let d = add(h, -z)?;
            let kd = mul(k, d)?;
            let qx = mul(k, sx)?;
            let qy = mul(k, sy)?;
            let norm = add(qx.abs(), qy.abs())?;
            if kd <= 0. || norm >= 1. {
                return Err(bad("oblique cone not certified full ellipse"));
            }
            // Bound the complete radial conic by kd/(1-|qx|-|qy|). The bound is
            // outward rounded, not used as geometric coordinates or integration.
            let maxr = (kd / add(1., -norm)?).next_up();
            let dz = (maxr * add(sx.abs(), sy.abs())?).next_up();
            if (z - dz).next_down() <= t || (z + dz).next_up() >= (h - t).next_down() {
                return Err(deg("oblique cone reaches cap/apex"));
            }
            let sign = n.z.signum();
            let dirs = [[1., 0.], [0., sign], [-1., 0.], [0., -sign]];
            let seam = b
                .edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
                .map(|e| e.id.clone())
                .collect::<Vec<_>>();
            let mut segs = vec![];
            for i in 0..4 {
                let a = dirs[i];
                let v = dirs[(i + 1) % 4];
                let xy = [
                    (a[0], a[1], 1.),
                    (a[0] + v[0], a[1] + v[1], 1.),
                    (2. * v[0], 2. * v[1], 2.),
                ];
                let mut points = [Vec3::zero(); 3];
                let mut weights = [0.; 3];
                for (j, (x, y, w)) in xy.into_iter().enumerate() {
                    let den = add(add(w, mul(qx, x)?)?, mul(qy, y)?)?;
                    if den <= 0. {
                        return Err(bad("nonpositive cone weight"));
                    }
                    let px = div(mul(kd, x)?, den)?;
                    let py = div(mul(kd, y)?, den)?;
                    let pz = add(add(z, mul(sx, px)?)?, mul(sy, py)?)?;
                    points[j] = Vec3::new(px, py, pz);
                    weights[j] = den;
                }
                segs.push(curve(
                    points,
                    weights,
                    wall,
                    if i == 0 || i == 3 {
                        seam.clone()
                    } else {
                        vec![]
                    },
                )?);
            }
            let q2 = add(mul(qx, qx)?, mul(qy, qy)?)?;
            let den = add(1., -q2)?;
            let area = PI * kd * kd * add(1., add(mul(sx, sx)?, mul(sy, sy)?)?)?.sqrt()
                / (den * den.sqrt());
            Ok(Some(checked_result(b, p, segs, area, None)?))
        }
        _ => Ok(None),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn plane(origin: Vec3, x: Vec3, y: Vec3, n: Vec3) -> Plane {
        Plane {
            origin,
            x_axis: x,
            y_axis: y,
            normal: n,
        }
    }
    fn pose() -> RigidPlacement {
        RigidPlacement::try_from(Plane::xy()).unwrap()
    }
    #[test]
    fn true_cylinder_ellipse_with_original_wall_and_seam() {
        let b = primitives::create_cylinder(BodyId("oblique-cylinder".into()), pose(), 4., 16.)
            .unwrap();
        let p = plane(
            Vec3::new(0., 0., 8.),
            Vec3::new(4., 0., -3.),
            Vec3::unit_y(),
            Vec3::new(3., 0., 4.),
        );
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!((s.area_m2() - 20. * PI).abs() < 1e-12);
        assert_eq!(s.loops()[0].segments().len(), 4);
        let c = s.affine_conic().unwrap();
        assert_eq!(c.center, Vec3::new(0., 0., 8.));
        assert_eq!(c.cosine, Vec3::new(4., 0., -3.));
        assert_eq!(c.sine, Vec3::new(0., 4., 0.));
        for (i, seg) in s.loops()[0].segments().iter().enumerate() {
            let Curve3D::NurbsCurve { curve } = seg.curve() else {
                panic!("not exact conic")
            };
            assert_eq!(
                curve
                    .control_points
                    .iter()
                    .map(|x| x.weight)
                    .collect::<Vec<_>>(),
                vec![1., 1., 2.]
            );
            assert_eq!(seg.face(), &b.faces[0].id);
            assert_eq!(seg.source_edges().len(), usize::from(i == 0 || i == 3));
        }
        assert!(section_body(
            &b,
            Plane {
                origin: Vec3::new(0., 0., 1.),
                ..p
            },
            1e-9
        )
        .is_err());
        assert!(section_body(
            &b,
            Plane {
                origin: Vec3::new(0., 0., 25.),
                ..p
            },
            1e-9
        )
        .unwrap()
        .loops()
        .is_empty());
    }
    #[test]
    fn true_oblique_sphere_single_trim() {
        let b = primitives::create_sphere(BodyId("oblique-sphere".into()), pose(), 65.).unwrap();
        let p = plane(
            Vec3::new(0., 0., 75.),
            Vec3::new(4., 0., 3.),
            Vec3::unit_y(),
            Vec3::new(-3., 0., 4.),
        );
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!((s.area_m2() - 625. * PI).abs() < 1e-9);
        let c = s.affine_conic().unwrap();
        assert_eq!(c.center, Vec3::new(-36., 0., 48.));
        assert_eq!(c.cosine, Vec3::new(20., 0., 15.));
        assert_eq!(c.sine, Vec3::new(0., 25., 0.));
        assert!(section_body(
            &b,
            Plane {
                origin: Vec3::zero(),
                ..p
            },
            1e-9
        )
        .is_err());
    }
    #[test]
    fn true_oblique_cone_rational_curve() {
        let b = primitives::create_cone(BodyId("oblique-cone".into()), pose(), 6., 24.).unwrap();
        let p = plane(
            Vec3::new(0., 0., 9.),
            Vec3::new(1., 0., 1.),
            Vec3::unit_y(),
            Vec3::new(-1., 0., 1.),
        );
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!((s.area_m2() - 60. * PI * (2f64 / 15.).sqrt()).abs() < 1e-9);
        assert_eq!(s.loops()[0].segments().len(), 4);
    }
}
