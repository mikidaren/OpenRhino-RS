//! Whole-behind-plane analytic visibility in a common physical world chart.
//! Curved straddling is deliberately not disguised as a clipped mesh.
use super::super::{
    boolean::classify::CertifiedSolid,
    projection::{project_body_edges_exact, ProjectedCurve, ProjectedEdge},
    projection_hlr::classify_projected_edges,
};
use super::background::SectionBackground;
use super::*;
fn d(x: f64) -> R<D> {
    D::from_f64(x)
}
fn add(a: f64, b: f64) -> R<f64> {
    d(a)?.add(d(b)?)?.to_f64()
}
fn vector(frame: Plane, v: Vec3) -> R<Vec3> {
    let dot = |a: f64, b: f64, c: f64| {
        d(a)?
            .mul(d(v.x)?)?
            .add(d(b)?.mul(d(v.y)?)?)?
            .add(d(c)?.mul(d(v.z)?)?)?
            .to_f64()
    };
    Ok(Vec3::new(
        dot(frame.x_axis.x, frame.y_axis.x, frame.normal.x)?,
        dot(frame.x_axis.y, frame.y_axis.y, frame.normal.y)?,
        dot(frame.x_axis.z, frame.y_axis.z, frame.normal.z)?,
    ))
}
fn plus(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}
fn pose(p: RigidPlacement) -> R<Plane> {
    let p = p.frame();
    let a = [
        Vec3::unit_x(),
        -Vec3::unit_x(),
        Vec3::unit_y(),
        -Vec3::unit_y(),
        Vec3::unit_z(),
        -Vec3::unit_z(),
    ];
    if ![p.x_axis, p.y_axis, p.normal].iter().all(|v| a.contains(v))
        || p.x_axis.cross(p.y_axis) != p.normal
    {
        return Err(bad(
            "mixed background requires exact signed-cardinal placements",
        ));
    }
    Ok(p)
}
fn local(frame: Plane, p: Plane) -> R<Plane> {
    let rev = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(frame.x_axis.x, frame.y_axis.x, frame.normal.x),
        y_axis: Vec3::new(frame.x_axis.y, frame.y_axis.y, frame.normal.y),
        normal: Vec3::new(frame.x_axis.z, frame.y_axis.z, frame.normal.z),
    };
    Ok(Plane {
        origin: vector(rev, plus(p.origin, -frame.origin)?)?,
        x_axis: vector(rev, p.x_axis)?,
        y_axis: vector(rev, p.y_axis)?,
        normal: vector(rev, p.normal)?,
    })
}
fn depth_bounds(b: &BrepBodyV2, view: &ProjectionFrame, t: f64) -> R<(f64, f64, bool)> {
    validate::validate(b, t)?;
    let depth = |p: Vec3| -> R<f64> { Ok(view.project_local_point(&b.placement, p)?[2]) };
    let mut z: Vec<f64> = vec![];
    if b.faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
    {
        CertifiedSolid::from_body(b, t)?;
        for v in &b.vertices {
            z.push(depth(v.position)?)
        }
        return Ok((
            z.iter().copied().fold(f64::INFINITY, f64::min),
            z.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            false,
        ));
    }
    if let Some(f) = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
    {
        let Surface3D::Cylinder { radius: r, .. } = f.surface else {
            return Err(bad("mixed background support mismatch"));
        };
        let h = f.domain.v.max;
        if *b != primitives::create_cylinder(b.id.clone(), b.placement, r, h)? {
            return Err(bad("mixed background cylinder not canonical"));
        }
        // Conservative rectangular hull of exact circle supports, never a mesh.
        for x in [-r, r] {
            for y in [-r, r] {
                for zz in [0., h] {
                    z.push(depth(Vec3::new(x, y, zz))?)
                }
            }
        }
    } else if let Some(f) = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Sphere { .. }))
    {
        let Surface3D::Sphere { radius: r, .. } = f.surface else {
            return Err(bad("mixed background support mismatch"));
        };
        if *b != primitives::create_sphere(b.id.clone(), b.placement, r)?
            && *b != primitives::create_hemisphere(b.id.clone(), b.placement, r)?
        {
            return Err(bad("mixed background sphere not canonical"));
        }
        for x in [-r, r] {
            for y in [-r, r] {
                for zz in [-r, r] {
                    z.push(depth(Vec3::new(x, y, zz))?)
                }
            }
        }
    } else {
        // The only other admitted closed family is a natural rectangular graph
        // with positive-weight control hull and planar straight companion walls.
        let splines = b
            .faces
            .iter()
            .filter_map(|f| {
                if let Surface3D::NurbsSurface { surface } = &f.surface {
                    Some(surface)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        let [s] = splines.as_slice() else {
            return Err(bad("mixed background unsupported curved supports"));
        };
        if s.control_points.is_empty()
            || s.control_points
                .iter()
                .any(|p| p.weight <= 0. || !p.weight.is_finite())
        {
            return Err(bad("mixed background invalid control hull"));
        }
        let width = s.control_points[s.control_points.len() - 1].pos.x;
        let height = s.control_points[s.num_v - 1].pos.y;
        if *b
            != sweep_extrude::create_heightfield_solid(
                b.id.clone(),
                b.placement.frame(),
                width,
                height,
                s,
                t,
            )?
        {
            return Err(bad("mixed background graph not canonical"));
        }
        for cp in &s.control_points {
            z.push(depth(cp.pos)?)
        }
        for v in &b.vertices {
            z.push(depth(v.position)?)
        }
    }
    Ok((
        z.iter().copied().fold(f64::INFINITY, f64::min),
        z.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        true,
    ))
}
fn affine_rails(mut e: ProjectedEdge) -> R<ProjectedEdge> {
    if let ProjectedCurve::Nurbs {
        degree,
        knots,
        controls,
    } = &e.curve
    {
        let n = *degree;
        if n == 0
            || controls.len() != n + 1
            || knots.len() != 2 * (n + 1)
            || e.domain != UNIT
            || knots[..=n].iter().any(|x| *x != 0.)
            || knots[n + 1..].iter().any(|x| *x != 1.)
            || controls.iter().any(|p| p.weight != controls[0].weight)
        {
            return Err(bad("mixed background nonaffine NURBS rail"));
        }
        let a = controls[0].position;
        let b = controls[n].position;
        for (i, p) in controls.iter().enumerate() {
            for k in 0..3 {
                if d(p.position[k])?
                    .mul(d(n as f64)?)?
                    .sub(
                        d(a[k])?
                            .mul(d((n - i) as f64)?)?
                            .add(d(b[k])?.mul(d(i as f64)?)?)?,
                    )?
                    .significand
                    != 0
                {
                    return Err(bad(
                        "mixed background NURBS rail not exact affine in master parameter",
                    ));
                }
            }
        }
        e.curve = ProjectedCurve::Line { start: a, end: b };
    }
    Ok(e)
}
pub(super) fn run(bodies: &[BrepBodyV2], section: &SectionResult, t: f64) -> R<SectionBackground> {
    let p = section.plane;
    let f = pose(section.placement)?;
    let world = Plane {
        origin: plus(f.origin, vector(f, p.origin)?)?,
        x_axis: vector(f, p.x_axis)?,
        y_axis: vector(f, p.y_axis)?,
        normal: vector(f, p.normal)?,
    };
    let frm = chart(world)?;
    if frm.axis_length_squared() != [1.; 3] {
        return Err(bad("mixed background requires unit physical chart"));
    }
    let mut masks = vec![];
    let mut edges = vec![];
    let mut caps = vec![];
    let mut ids = BTreeSet::new();
    let mut selected = false;
    for b in bodies {
        let pose = pose(b.placement)?;
        if !ids.insert(b.id.clone()) {
            return Err(bad("duplicate mixed background source"));
        }
        if b.id == section.body {
            if b.placement != section.placement || section_body(b, p, t)? != *section {
                return Err(bad("mixed background source section mismatch"));
            }
            selected = true
        }
        let (lo, hi, curved) = depth_bounds(b, &frm, t)?;
        if lo > t {
            continue;
        }
        if hi < -t {
            edges.extend(
                project_body_edges_exact(b, &frm, t)?
                    .into_iter()
                    .map(affine_rails)
                    .collect::<R<Vec<_>>>()?,
            );
            masks.push(b.clone());
            continue;
        }
        if curved {
            return Err(deg("curved background straddles or touches cut"));
        }
        let cut = local(pose, world)?;
        let mut piece = b.clone();
        piece.placement = RigidPlacement::try_from(Plane::xy())?;
        let cap = FaceId(format!("{}/section-background-cap", b.id.0));
        let positive = BodyId(format!("{}/section-positive-discard", b.id.0));
        let split = edit::split_plane(&piece, cut, b.id.clone(), positive, cap.clone(), t)?;
        let mut neg = split.negative;
        neg.placement = b.placement;
        for mut e in project_body_edges_exact(b, &frm, t)? {
            let ProjectedCurve::Line { start, end } = e.curve else {
                return Err(bad("mixed background crossing nonlinear rail"));
            };
            let (a, z) = (start[2], end[2]);
            if a.abs() <= t || z.abs() <= t {
                return Err(deg("mixed background cut contacts rail endpoint"));
            }
            if a > 0. && z > 0. {
                continue;
            }
            if a.signum() != z.signum() {
                let q = d(-a)?.div_exact(d(z)?.sub(d(a)?)?)?.to_f64()?;
                if !(0. < q && q < 1.) {
                    return Err(bad("mixed background rail parameter"));
                }
                if a < 0. {
                    e.domain.max = q
                } else {
                    e.domain.min = q
                }
            }
            edges.push(e);
        }
        caps.push((b.id.clone(), cap));
        masks.push(neg);
    }
    if !selected {
        return Err(bad("mixed background missing selected body"));
    }
    let spans = if edges.is_empty() {
        vec![]
    } else {
        classify_projected_edges(&edges, &masks, &frm, t)?
    };
    Ok(SectionBackground {
        proof: section.clone(),
        plane: p,
        placement: section.placement,
        body: section.body.clone(),
        edges,
        spans,
        synthetic_caps: caps,
    })
}
#[cfg(test)]
mod tests {
    use super::super::super::projection_hlr::Visibility;
    use super::super::background::section_background;
    use super::*;
    fn p(x: f64, y: f64, z: f64) -> RigidPlacement {
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(x, y, z),
            ..Plane::xy()
        })
        .unwrap()
    }
    #[test]
    fn actual_curved_background_multiple_placements() {
        let cut =
            primitives::create_box(BodyId("cut".into()), p(-8., 12., 4.), 4., 2., 8.).unwrap();
        let rear =
            primitives::create_box(BodyId("rear".into()), p(-8., -3., -8.), 64., 6., 1.).unwrap();
        let sphere = primitives::create_sphere(BodyId("sphere".into()), p(0., 0., 0.), 5.).unwrap();
        let c1 =
            primitives::create_cylinder(BodyId("column-1".into()), p(16., 0., 0.), 5., 4.).unwrap();
        let c2 =
            primitives::create_cylinder(BodyId("column-2".into()), p(32., 0., 0.), 5., 4.).unwrap();
        let k = vec![0., 0., 0., 1., 1., 1.];
        let cps = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    crate::ControlPoint::unweighted(Vec3::new(
                        4. * i as f64,
                        4. * j as f64,
                        if i == 1 && j == 1 { 6. } else { 2. },
                    ))
                })
            })
            .collect();
        let s = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cps).unwrap();
        let roof = sweep_extrude::create_heightfield_solid(
            BodyId("roof".into()),
            p(44., -4., 0.).frame(),
            8.,
            8.,
            &s,
            1e-9,
        )
        .unwrap();
        let front = primitives::create_sphere(BodyId("front".into()), p(0., 0., 10.), 1.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 4.),
            ..Plane::xy()
        };
        let section = section_body(&cut, p, 1e-9).unwrap();
        let bg = section_background(
            &[cut.clone(), rear.clone(), sphere, c1, c2, roof, front],
            &section,
            1e-9,
        )
        .unwrap();
        assert_eq!(bg.synthetic_caps().len(), 1);
        assert!(bg.edges().iter().all(|e| e.body.0 != "front"));
        let rail=rear.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.y==0.&&end.y==0.&&start.z==1.&&end.z==1.&&(start.x-end.x).abs()==64.)).unwrap();
        let spans = bg
            .spans()
            .iter()
            .filter(|s| {
                s.body == rear.id && s.edge == rail.id && s.visibility == Visibility::Hidden
            })
            .collect::<Vec<_>>();
        assert_eq!(spans.len(), 4);
        let mut intervals = spans
            .iter()
            .map(|s| [s.interval.min, s.interval.max])
            .collect::<Vec<_>>();
        intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(
            intervals,
            vec![
                [1. / 16., 3. / 16.],
                [5. / 16., 7. / 16.],
                [9. / 16., 11. / 16.],
                [13. / 16., 15. / 16.]
            ]
        );
        for body in ["sphere", "column-1", "column-2", "roof"] {
            assert!(spans
                .iter()
                .any(|s| s.occluders.iter().any(|o| o.body.0 == body)))
        }
    }
}
