//! Exact nonplanar bilinear graph cut by a tilted plane. The original
//! biquadratic tensor must be an exact degree elevation, not fitted.
use super::*;
fn d(x: f64) -> R<D> {
    D::from_f64(x)
}
fn add(x: f64, y: f64) -> R<f64> {
    d(x)?.add(d(y)?)?.to_f64()
}
fn mul(x: f64, y: f64) -> R<f64> {
    d(x)?.mul(d(y)?)?.to_f64()
}
fn div(x: f64, y: f64) -> R<f64> {
    d(x)?.div_exact(d(y)?)?.to_f64()
}
pub(super) fn edge(b: &BrepBodyV2, a: &Face, c: &Face) -> R<EdgeId> {
    let edges = |f: &Face| -> R<BTreeSet<EdgeId>> {
        let lid = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| bad("roof boundary missing"))?;
        let l = b
            .loops
            .iter()
            .find(|l| &l.id == lid)
            .ok_or_else(|| bad("roof boundary missing"))?;
        l.coedges
            .iter()
            .map(|id| {
                b.coedges
                    .iter()
                    .find(|e| &e.id == id)
                    .map(|e| e.edge.clone())
                    .ok_or_else(|| bad("roof coedge missing"))
            })
            .collect()
    };
    let a = edges(a)?;
    let c = edges(c)?;
    let both = a.intersection(&c).collect::<Vec<_>>();
    if both.len() != 1 {
        return Err(bad("ambiguous tilted roof edge ownership"));
    }
    Ok(both[0].clone())
}
pub(super) fn section(
    b: &BrepBodyV2,
    p: Plane,
    t: f64,
    roof: &Face,
    s: &crate::NurbsSurface,
    w: f64,
    h: f64,
) -> R<SectionResult> {
    let slope = div(-p.normal.y, p.normal.z)?;
    if p.normal.x != 0. || p.normal.z <= 0. || slope <= 0. {
        return Err(bad("tilted roof needs positive transverse Y slope"));
    }
    let z0 = add(p.origin.z, -mul(slope, p.origin.y)?)?;
    let z = |i: usize, j: usize| s.control_points[3 * i + j].pos.z;
    let aa = z(0, 0);
    let bb = add(z(2, 0), -aa)?;
    let cc = add(z(0, 2), -aa)?;
    let dd = add(add(z(2, 2), -z(2, 0))?, -cc)?;
    for i in 0..3 {
        for j in 0..3 {
            let u = i as f64 * 0.5;
            let v = j as f64 * 0.5;
            let wanted = add(
                add(aa, mul(bb, u)?)?,
                add(mul(cc, v)?, mul(dd, mul(u, v)?)?)?,
            )?;
            if z(i, j) != wanted {
                return Err(bad("tilted graph not exact bilinear degree elevation"));
            }
        }
    }
    let n0 = add(aa, -z0)?;
    let n1 = add(n0, bb)?;
    let e0 = add(mul(slope, h)?, -cc)?;
    let e1 = add(e0, -dd)?;
    if z0 <= t
        || n0 <= t
        || n1 <= t
        || e0 <= n0
        || e1 <= n1
        || (e0 - n0).next_down() <= t
        || (e1 - n1).next_down() <= t
    {
        return Err(deg("tilted roof crosses footprint or floor boundary"));
    }
    let weights = [e0, mul(add(e0, e1)?, 0.5)?, e1];
    let xs = [0., mul(mul(w, e0)?, 0.5)?, mul(w, e1)?];
    let ys = [mul(h, n0)?, mul(mul(h, add(n0, n1)?)?, 0.5)?, mul(h, n1)?];
    let mut points = [Vec3::zero(); 3];
    for i in 0..3 {
        let x = div(xs[i], weights[i])?;
        let y = div(ys[i], weights[i])?;
        points[i] = Vec3::new(x, y, add(z0, mul(slope, y)?)?);
    }
    // Integral of (n0+B*u)/(e0+F*u). Restrict log to a power-of-two
    // ratio, for which the persisted scalar uses the deterministic LN_2.
    let f = add(e1, -e0)?;
    let integral = if f == 0. {
        div(mul(add(n0, n1)?, 0.5)?, e0)?
    } else {
        let ratio = div(e1, e0)?;
        if !ratio.is_finite() || ratio <= 0. {
            return Err(bad("tilted roof log ratio"));
        }
        let bits = ratio.to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
        if bits & ((1u64 << 52) - 1) != 0 || exp.abs() > 32 {
            return Err(bad(
                "tilted roof analytic logarithm outside certified profile",
            ));
        }
        let b_over_f = div(bb, f)?;
        let coeff = div(add(n0, -mul(b_over_f, e0)?)?, f)?;
        b_over_f + coeff * (exp as f64) * std::f64::consts::LN_2
    };
    let area = w * h * (1. + slope * slope).sqrt() * integral;
    if !area.is_finite() || area <= 0. || area > 1e8 {
        return Err(bad("tilted roof area budget"));
    }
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
    let find = |n: Vec3| {
        b.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if if f.orientation==Orientation::Forward{frame.normal==n}else{frame.normal== -n})).ok_or_else(||bad("tilted roof side owner missing"))
    };
    let faces = [
        find(-Vec3::unit_y())?,
        find(Vec3::unit_x())?,
        roof,
        find(-Vec3::unit_x())?,
    ];
    let endpoints = [
        Vec3::new(0., 0., z0),
        Vec3::new(w, 0., z0),
        points[2],
        points[0],
    ];
    let frm = chart(p)?;
    for v in endpoints.into_iter().chain(points) {
        if frm.project_point(v)?[2] != 0. {
            return Err(bad("tilted roof exact plane residual"));
        }
    }
    let mut segments = vec![];
    for i in 0..4 {
        let geom = if i == 2 {
            Curve3D::NurbsCurve { curve: c.clone() }
        } else {
            Curve3D::Line {
                start: endpoints[i],
                end: endpoints[(i + 1) % 4],
            }
        };
        segments.push(SectionSegment {
            curve: geom,
            domain: UNIT,
            orientation: if i == 2 {
                Orientation::Reversed
            } else {
                Orientation::Forward
            },
            face: faces[i].id.clone(),
            source_edges: vec![
                edge(b, faces[(i + 3) % 4], faces[i])?,
                edge(b, faces[i], faces[(i + 1) % 4])?,
            ],
        });
    }
    Ok(result(
        b,
        p,
        vec![SectionLoop {
            segments,
            signed_area_m2: area,
            nesting_depth: 0,
        }],
        area,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn true_bilinear_tilted_roof_has_rational_section() {
        let k = vec![0., 0., 0., 1., 1., 1.];
        let points = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    crate::ControlPoint::unweighted(Vec3::new(
                        3. * i as f64,
                        3. * j as f64,
                        4. + (4. - i as f64) * j as f64 * 0.5,
                    ))
                })
            })
            .collect();
        let s = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, points).unwrap();
        let b = sweep_extrude::create_heightfield_solid(
            BodyId("tilted-roof".into()),
            Plane::xy(),
            6.,
            6.,
            &s,
            1e-9,
        )
        .unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 3.),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::new(0., 1., 1.),
            normal: Vec3::new(0., -1., 1.),
        };
        let x = section_body(&b, p, 1e-9).unwrap();
        assert!((x.area_m2() - 18. * 2f64.sqrt() * std::f64::consts::LN_2).abs() < 1e-10);
        let Curve3D::NurbsCurve { curve } = x.loops()[0].segments()[2].curve() else {
            panic!("not rational")
        };
        assert_eq!(
            curve
                .control_points
                .iter()
                .map(|c| (c.pos, c.weight))
                .collect::<Vec<_>>(),
            vec![
                (Vec3::new(0., 3., 6.), 2.),
                (Vec3::new(2., 2., 5.), 3.),
                (Vec3::new(6., 1.5, 4.5), 4.)
            ]
        );
    }
}
