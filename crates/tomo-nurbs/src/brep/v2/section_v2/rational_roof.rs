//! Central oblique vertical cuts of certified bounded weighted roofs.
//! Radial XY map fixes the central line as a locus; homogeneous Bernstein
//! restriction yields a true quartic with original source ownership.
use super::super::measure::Iv;
use super::*;
fn d(x: f64) -> R<D> {
    D::from_f64(x)
}
fn plus(a: f64, b: f64) -> R<f64> {
    d(a)?.add(d(b)?)?.to_f64()
}
fn times(a: f64, b: f64) -> R<f64> {
    d(a)?.mul(d(b)?)?.to_f64()
}
fn prod(a: Iv, b: Iv) -> Iv {
    let v = [a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi];
    Iv {
        lo: v.into_iter().fold(f64::INFINITY, f64::min).next_down(),
        hi: v.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
    }
}
fn area(w: f64, h: f64, e: f64, c: f64, weight: f64) -> R<[f64; 2]> {
    let n = 32768usize;
    let mut sum = Iv::exact(0.);
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let v = 0.25 + 0.5 * u;
        // u,v and their complements are exact dyadic at every node.
        let g = prod(
            prod(Iv::exact(u), Iv::exact(1. - u)),
            prod(Iv::exact(v), Iv::exact(1. - v)),
        )
        .scale(4.);
        let den = Iv::exact(1.).plus(g.scale(plus(weight, -1.)?));
        let f = Iv::exact(1.).deweight(den)?.deweight(den)?;
        sum = sum.plus(f.scale(if i == 0 || i == n { 0.5 } else { 1. }));
    }
    let integral = sum.scale(1. / n as f64);
    // For the certified center weight, |g'|<=1.25, |g''|<=4.5,
    // D>=7/8, |D'|<=.625, |D''|<=2.25, hence |(D^-2)''|<12.
    // Composite trapezoid absolute error <=1/n^2, enlarged outward.
    let err = 1. / ((n * n) as f64);
    let integral = Iv {
        lo: (integral.lo - err).next_down(),
        hi: (integral.hi + err).next_up(),
    };
    let shift = plus(weight, -1.)?;
    let gamma = Iv::exact(plus(c, -e)?)
        .scale(weight)
        .deweight(Iv::exact(shift.abs()))?
        .scale(shift.signum());
    // deweight only accepts positive denominator; handle negative weight shift.
    let length2 = d(w)?
        .mul(d(w)?)?
        .add(d(h * 0.5)?.mul(d(h * 0.5)?)?)?
        .to_f64()?;
    let length = length2.sqrt();
    let l = Iv {
        lo: length.next_down(),
        hi: length.next_up(),
    };
    let a = prod(
        l,
        Iv::exact(e)
            .plus(gamma.scale(0.5))
            .plus(prod(gamma.scale(-0.5), integral)),
    );
    if !a.lo.is_finite() || !a.hi.is_finite() || a.lo <= 0. || (a.hi - a.lo).next_up() > 1e-6 {
        return Err(bad("weighted roof section area interval exceeds 1e-6"));
    }
    Ok([a.lo, a.hi])
}
pub(super) fn section(b: &BrepBodyV2, p: Plane, t: f64) -> R<Option<SectionResult>> {
    let Some((roof, s)) = b.faces.iter().find_map(|f| match &f.surface {
        Surface3D::NurbsSurface { surface }
            if surface.control_points.iter().any(|p| p.weight != 1.) =>
        {
            Some((f, surface))
        }
        _ => None,
    }) else {
        return Ok(None);
    };
    if (s.num_u, s.num_v) != (3, 3) {
        return Err(bad("weighted roof profile unsupported"));
    }
    let w = s.control_points[6].pos.x;
    let h = s.control_points[2].pos.y;
    let (e, c, weight) = super::super::roof_graph::bounded_rational_roof(s, w, h, t)
        .ok_or_else(|| bad("weighted roof lacks radial graph proof"))?;
    if *b != sweep_extrude::create_heightfield_solid(b.id.clone(), b.placement.frame(), w, h, s, t)?
    {
        return Err(bad("weighted roof canonical source mismatch"));
    }
    let y0 = times(h, 0.25)?;
    let y1 = times(h, 0.75)?;
    let frm = chart(p)?;
    if p.normal.z != 0.
        || p.normal.dot(Vec3::new(h * 0.5, -w, 0.)) <= 0.
        || frm.project_point(Vec3::new(0., y0, 0.))?[2] != 0.
        || frm.project_point(Vec3::new(w, y1, 0.))?[2] != 0.
    {
        return Err(bad(
            "weighted roof requires exact central vertical cut v=1/4+u/2",
        ));
    }
    // Quadratic blossom weights at (.25,.25), (.25,.75), (.75,.75).
    let blends = [
        [0.5625, 0.375, 0.0625],
        [0.1875, 0.625, 0.1875],
        [0.0625, 0.375, 0.5625],
    ];
    let mut rows = [[[D::ZERO; 4]; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                let cp = s.control_points[i * 3 + k];
                for (l, x) in [cp.pos.x, cp.pos.y, cp.pos.z, 1.].into_iter().enumerate() {
                    rows[i][j][l] =
                        rows[i][j][l].add(d(x)?.mul(d(cp.weight)?)?.mul(d(blends[j][k])?)?)?;
                }
            }
        }
    }
    let bins = [1., 2., 1.];
    let scale = [3., 0.75, 0.5, 0.75, 3.];
    let mut net = vec![];
    for k in 0..5 {
        let mut h = [D::ZERO; 4];
        for i in 0..3 {
            if k >= i && k - i < 3 {
                let j = k - i;
                let f = times(times(bins[i], bins[j])?, scale[k])?;
                for l in 0..4 {
                    h[l] = h[l].add(rows[i][j][l].mul(d(f)?)?)?
                }
            }
        }
        let weight = h[3].to_f64()?;
        if weight <= 0. {
            return Err(bad("weighted section nonpositive homogeneous weight"));
        }
        let p = Vec3::new(
            h[0].div_exact(h[3])?.to_f64()?,
            h[1].div_exact(h[3])?.to_f64()?,
            h[2].div_exact(h[3])?.to_f64()?,
        );
        if frm.project_point(p)?[2] != 0. {
            return Err(bad("weighted section exact plane residual"));
        }
        net.push(crate::ControlPoint::new(p, weight));
    }
    let curve =
        crate::NurbsCurve::new(4, vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.], net, false)?;
    let find = |n: Vec3| {
        b.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if if f.orientation==Orientation::Forward{frame.normal==n}else{frame.normal== -n})).ok_or_else(||bad("weighted roof wall owner"))
    };
    let faces = [
        find(-Vec3::unit_z())?,
        find(Vec3::unit_x())?,
        roof,
        find(-Vec3::unit_x())?,
    ];
    let pts = [
        Vec3::new(0., y0, 0.),
        Vec3::new(w, y1, 0.),
        Vec3::new(w, y1, e),
        Vec3::new(0., y0, e),
    ];
    if curve.control_points.first().unwrap().pos != pts[3]
        || curve.control_points.last().unwrap().pos != pts[2]
    {
        return Err(bad("weighted roof endpoint mismatch"));
    }
    let mut segments = vec![];
    for i in 0..4 {
        segments.push(SectionSegment {
            curve: if i == 2 {
                Curve3D::NurbsCurve {
                    curve: curve.clone(),
                }
            } else {
                Curve3D::Line {
                    start: pts[i],
                    end: pts[(i + 1) % 4],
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
                super::tilted_roof::edge(b, faces[(i + 3) % 4], faces[i])?,
                super::tilted_roof::edge(b, faces[i], faces[(i + 1) % 4])?,
            ],
        })
    }
    let bounds = area(w, h, e, c, weight)?;
    let a = bounds[0] + (bounds[1] - bounds[0]) * 0.5;
    let mut out = result(
        b,
        p,
        vec![SectionLoop {
            segments,
            signed_area_m2: a,
            nesting_depth: 0,
        }],
        a,
    );
    out.area_bounds_m2 = Some(bounds);
    Ok(Some(out))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_weighted_roof_central_quartic_and_area_interval() {
        let k = vec![0., 0., 0., 1., 1., 1.];
        let cps = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    crate::ControlPoint::new(
                        Vec3::new(
                            14.5 * i as f64,
                            21.75 * j as f64,
                            if i == 1 && j == 1 {
                                4. + 551. / 64.
                            } else {
                                4.
                            },
                        ),
                        if i == 1 && j == 1 { 0.5 } else { 1. },
                    )
                })
            })
            .collect();
        let s = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cps).unwrap();
        let b = sweep_extrude::create_heightfield_solid(
            BodyId("weighted-roof".into()),
            Plane::xy(),
            29.,
            43.5,
            &s,
            1e-9,
        )
        .unwrap();
        let q = Plane {
            origin: Vec3::new(0., 10.875, 0.),
            x_axis: Vec3::new(4., 3., 0.),
            y_axis: Vec3::unit_z(),
            normal: Vec3::new(3., -4., 0.),
        };
        let s = section_body(&b, q, 1e-9).unwrap();
        let a = s.area_bounds_m2().unwrap();
        assert!(a[1] - a[0] <= 1e-6);
        let Curve3D::NurbsCurve { curve } = s.loops()[0].segments()[2].curve() else {
            panic!("not true quartic")
        };
        assert_eq!(curve.degree, 4);
        assert_eq!(
            curve
                .control_points
                .iter()
                .map(|p| p.weight)
                .collect::<Vec<_>>(),
            vec![3., 87. / 32., 19. / 8., 87. / 32., 3.]
        );
        assert_eq!(
            curve.control_points[2].pos,
            Vec3::new(14.5, 21.75, 4. + 145. / 64.)
        );
        assert!(a[0] <= 173.93718924832288 && a[1] >= 173.93718924832288);
    }
}
