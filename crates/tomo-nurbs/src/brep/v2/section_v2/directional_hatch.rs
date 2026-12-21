//! Exact dyadic line/conic intersections in a physical, orthogonal paper chart.
//! Section topology is already certified by its producer; no polygonization.
use super::hatch::{HatchDirection, HatchEndpoint, HatchSegment};
use super::projection::{project_curve_exact, ProjectedCurve};
use super::*;
type Pt = [f64; 2];
fn dd(x: f64) -> R<D> {
    D::from_f64(x)
}
fn dot(a: Pt, b: Pt) -> R<D> {
    dd(a[0])?.mul(dd(b[0])?)?.add(dd(a[1])?.mul(dd(b[1])?)?)
}
fn metric(q: [f64; 3], scale: Pt) -> R<Pt> {
    if q[2] != 0. {
        return Err(bad("hatch support off section"));
    }
    Ok([
        dd(q[0])?.div_exact(dd(scale[0])?)?.to_f64()?,
        dd(q[1])?.div_exact(dd(scale[1])?)?.to_f64()?,
    ])
}
fn endpoint(li: usize, si: usize, seg: &SectionSegment) -> HatchEndpoint {
    HatchEndpoint {
        loop_index: li,
        segment_index: si,
        face: seg.face().clone(),
    }
}
enum Support {
    Line {
        a: Pt,
        b: Pt,
        owner: HatchEndpoint,
    },
    Conic {
        c: Pt,
        a: Pt,
        b: Pt,
        owners: Vec<HatchEndpoint>,
    },
}
fn supports(s: &SectionResult) -> R<Vec<Support>> {
    let frm = chart(s.plane)?;
    let l = frm.axis_length_squared();
    let scale = [
        dd(l[0])?.sqrt_exact()?.to_f64()?,
        dd(l[1])?.sqrt_exact()?.to_f64()?,
    ];
    let identity = RigidPlacement::try_from(Plane::xy())?;
    if let Some(c) = s.affine_conic() {
        let [ring] = s.loops() else {
            return Err(bad("conic metadata ring mismatch"));
        };
        if ring.segments().len() != 4 {
            return Err(bad("conic metadata master mismatch"));
        }
        let vector = chart(Plane {
            origin: Vec3::zero(),
            ..s.plane
        })?;
        return Ok(vec![Support::Conic {
            c: metric(frm.project_point(c.center)?, scale)?,
            a: metric(vector.project_point(c.cosine)?, scale)?,
            b: metric(vector.project_point(c.sine)?, scale)?,
            owners: ring
                .segments()
                .iter()
                .enumerate()
                .map(|(i, x)| endpoint(0, i, x))
                .collect(),
        }]);
    }
    let mut out = vec![];
    for (li, ring) in s.loops().iter().enumerate() {
        if let [a, b] = ring.segments() {
            if matches!(a.curve(), Curve3D::Arc { .. }) && matches!(b.curve(), Curve3D::Arc { .. })
            {
                let ca = project_curve_exact(a.curve(), &identity, &frm)?;
                let cb = project_curve_exact(b.curve(), &identity, &frm)?;
                if ca != cb {
                    return Err(bad("half-arc conic frames differ"));
                }
                let ProjectedCurve::Conic {
                    center,
                    cosine,
                    sine,
                } = ca
                else {
                    return Err(bad("half-arc support"));
                };
                let (pi, tau) = (std::f64::consts::PI, std::f64::consts::TAU);
                let half = |r: ParameterRange| {
                    if (r.min == 0. && r.max == pi) || (r.min == -tau && r.max == -pi) {
                        Some(0)
                    } else if (r.min == pi && r.max == tau) || (r.min == -pi && r.max == 0.) {
                        Some(1)
                    } else {
                        None
                    }
                };
                let i = half(a.domain()).ok_or_else(|| bad("unsupported half arc range"))?;
                let j = half(b.domain()).ok_or_else(|| bad("unsupported half arc range"))?;
                if i == j {
                    return Err(bad("noncomplementary half arc"));
                }
                let mut owners = vec![endpoint(li, 0, a), endpoint(li, 1, b)];
                if i == 1 {
                    owners.swap(0, 1);
                }
                out.push(Support::Conic {
                    c: metric(center, scale)?,
                    a: metric(cosine, scale)?,
                    b: metric(sine, scale)?,
                    owners,
                });
                continue;
            }
        }
        for (si, seg) in ring.segments().iter().enumerate() {
            let owner = endpoint(li, si, seg);
            let c = project_curve_exact(seg.curve(), &identity, &frm)?;
            match c {
                ProjectedCurve::Line { start, end } if seg.domain() == UNIT => {
                    out.push(Support::Line {
                        a: metric(start, scale)?,
                        b: metric(end, scale)?,
                        owner,
                    })
                }
                ProjectedCurve::Conic {
                    center,
                    cosine,
                    sine,
                } if seg.domain().min == 0. && seg.domain().max == std::f64::consts::TAU => out
                    .push(Support::Conic {
                        c: metric(center, scale)?,
                        a: metric(cosine, scale)?,
                        b: metric(sine, scale)?,
                        owners: vec![owner],
                    }),
                _ => return Err(bad("hatch requires certified lines or full affine conics")),
            }
        }
    }
    if out.len() > 4096 {
        return Err(bad("hatch support budget"));
    }
    Ok(out)
}
fn single(
    s: &SectionResult,
    shape: &[Support],
    d: Pt,
    spacing: f64,
    phase: f64,
) -> R<Vec<HatchSegment>> {
    if !spacing.is_finite()
        || spacing <= 0.
        || !phase.is_finite()
        || d == [0., 0.]
        || d.iter().any(|x| !x.is_finite())
    {
        return Err(bad("invalid exact hatch direction/pitch"));
    }
    let n = [-d[1], d[0]];
    let norm = dot(d, d)?.sqrt_exact()?;
    let step = dd(spacing)?.mul(norm)?.to_f64()?;
    let off = dd(phase)?.mul(norm)?.to_f64()?;
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for x in shape {
        let (a, b) = match x {
            Support::Line { a, b, .. } => {
                let a = dot(n, *a)?.to_f64()?;
                let b = dot(n, *b)?.to_f64()?;
                (a.min(b), a.max(b))
            }
            Support::Conic { c, a, b, .. } => {
                let z = dot(n, *c)?.to_f64()?;
                let x = dot(n, *a)?.to_f64()?;
                let y = dot(n, *b)?.to_f64()?;
                let r = dot([x, y], [x, y])?.sqrt_exact()?.to_f64()?;
                (dd(z)?.sub(dd(r)?)?.to_f64()?, dd(z)?.add(dd(r)?)?.to_f64()?)
            }
        };
        lo = lo.min(a);
        hi = hi.max(b)
    }
    if shape.is_empty() {
        return Ok(vec![]);
    }
    let station = |k: i64| -> R<f64> {
        if k.unsigned_abs() > 1_000_000 {
            return Err(bad("hatch index budget"));
        }
        dd(k as f64)?.mul(dd(step)?)?.add(dd(off)?)?.to_f64()
    };
    let guess = ((lo - off) / step).floor();
    if !guess.is_finite() || guess.abs() > 999_998. {
        return Err(bad("hatch row index"));
    }
    let mut k = guess as i64;
    if station(k)? > lo {
        k -= 1
    } else if station(k + 1)? <= lo {
        k += 1
    }
    if station(k)? > lo || station(k + 1)? <= lo {
        return Err(bad("uncertified first row"));
    }
    k += 1;
    let mut out = vec![];
    for _ in 0..4096 {
        let h = station(k)?;
        if h >= hi {
            return Ok(out);
        }
        if h <= lo {
            return Err(bad("hatch row outside interval"));
        }
        let mut hits = vec![];
        for x in shape {
            match x {
                Support::Line { a, b, owner } => {
                    let va = dot(n, *a)?.to_f64()?;
                    let vb = dot(n, *b)?.to_f64()?;
                    if h == va || h == vb {
                        return Err(bad("hatch row meets section vertex"));
                    }
                    if h > va.min(vb) && h < va.max(vb) {
                        let den = dd(vb)?.sub(dd(va)?)?;
                        let off = dd(h)?.sub(dd(va)?)?;
                        let f = |i: usize| {
                            dd(a[i])?
                                .mul(den)?
                                .add(dd(b[i])?.sub(dd(a[i])?)?.mul(off)?)?
                                .div_exact(den)?
                                .to_f64()
                        };
                        hits.push(([f(0)?, f(1)?], owner.clone()));
                    }
                }
                Support::Conic { c, a, b, owners } => {
                    let na = dot(n, *a)?;
                    let nb = dot(n, *b)?;
                    let off = dd(h)?.sub(dot(n, *c)?)?;
                    let den = na.mul(na)?.add(nb.mul(nb)?)?;
                    let delta = den.sub(off.mul(off)?)?;
                    if delta.significand < 0 {
                        continue;
                    }
                    if delta.significand == 0 {
                        return Err(bad("hatch tangent interior ring"));
                    }
                    let q = delta.sqrt_exact()?;
                    for side in [1., -1.] {
                        let signed = q.mul(dd(side)?)?;
                        let cn = na.mul(off)?.add(nb.mul(signed)?)?;
                        let sn = nb.mul(off)?.sub(na.mul(signed)?)?;
                        if cn
                            .mul(cn)?
                            .add(sn.mul(sn)?)?
                            .sub(den.mul(den)?)?
                            .significand
                            != 0
                        {
                            return Err(bad("uncertified conic root"));
                        }
                        let f = |i: usize| {
                            dd(c[i])?
                                .mul(den)?
                                .add(dd(a[i])?.mul(cn)?)?
                                .add(dd(b[i])?.mul(sn)?)?
                                .div_exact(den)?
                                .to_f64()
                        };
                        let pt = [f(0)?, f(1)?];
                        let idx = if owners.len() == 1 {
                            0
                        } else if owners.len() == 2 {
                            usize::from(sn.significand < 0)
                        } else if sn.significand >= 0 {
                            if cn.significand >= 0 {
                                0
                            } else {
                                1
                            }
                        } else if cn.significand <= 0 {
                            2
                        } else {
                            3
                        };
                        hits.push((pt, owners[idx].clone()));
                    }
                }
            }
        }
        let mut projected = hits
            .into_iter()
            .map(|(p, o)| {
                if dot(n, p)?.sub(dd(h)?)?.significand != 0 {
                    return Err(bad("hatch root row incidence"));
                }
                Ok((dot(d, p)?.to_f64()?, p, o))
            })
            .collect::<R<Vec<_>>>()?;
        projected.sort_by(|a, b| a.0.total_cmp(&b.0));
        if projected.len() % 2 != 0 || projected.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err(bad("ambiguous hatch crossings"));
        }
        for q in projected.chunks_exact(2) {
            if out.len() >= 32768 {
                return Err(bad("hatch stroke budget"));
            }
            out.push(HatchSegment {
                body: s.body.clone(),
                start: q[0].1,
                end: q[1].1,
                source_start: q[0].2.clone(),
                source_end: q[1].2.clone(),
            });
        }
        k += 1
    }
    Err(bad("hatch row budget"))
}
pub(super) fn run(s: &SectionResult, spec: HatchDirection) -> R<Vec<HatchSegment>> {
    let shape = supports(s)?;
    let mut out = single(s, &shape, spec.direction, spec.spacing_m, spec.phase_m)?;
    if spec.cross {
        out.extend(single(
            s,
            &shape,
            [-spec.direction[1], spec.direction[0]],
            spec.spacing_m,
            spec.phase_m,
        )?);
    }
    if out.len() > 32768 {
        return Err(bad("combined hatch stroke budget"));
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::super::hatch::{hatch_with_spec, HatchSpec};
    use super::*;
    #[test]
    fn circle_and_oblique_ellipse_native_hatch() {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let b = primitives::create_cylinder(BodyId("circle".into()), pose, 5., 10.).unwrap();
        let r = section_body(
            &b,
            Plane {
                origin: Vec3::new(0., 0., 4.),
                ..Plane::xy()
            },
            1e-9,
        )
        .unwrap();
        let h = hatch_with_spec(
            &r,
            HatchSpec {
                spacing_m: 6.,
                phase_m: 3.,
                angle_deg: 0,
                cross: true,
            },
        )
        .unwrap();
        assert_eq!(h.len(), 4);
        assert_eq!(h[0].start, [-4., -3.]);
        assert_eq!(h[0].end, [4., -3.]);
        assert!(hatch_with_spec(
            &r,
            HatchSpec {
                spacing_m: 2.,
                phase_m: 0.,
                angle_deg: 0,
                cross: false
            }
        )
        .is_err());
        let b = primitives::create_cylinder(BodyId("ellipse".into()), pose, 20., 64.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 32.),
            x_axis: Vec3::new(4., 0., -3.),
            y_axis: Vec3::unit_y(),
            normal: Vec3::new(3., 0., 4.),
        };
        let s = section_body(&b, p, 1e-9).unwrap();
        let h = hatch_with_spec(
            &s,
            HatchSpec {
                spacing_m: 12.,
                phase_m: 0.,
                angle_deg: 0,
                cross: false,
            },
        )
        .unwrap();
        assert_eq!(
            h.iter().map(|x| (x.start, x.end)).collect::<Vec<_>>(),
            vec![
                ([-20., -12.], [20., -12.]),
                ([-25., 0.], [25., 0.]),
                ([-20., 12.], [20., 12.])
            ]
        );
    }
    #[test]
    fn actual_directional_polygon_hole_clips_all_eight_strokes() {
        use super::super::super::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let ring = |a: f64, b: f64| {
            let p = [[a, a], [b, a], [b, b], [a, b]];
            (0..4)
                .map(|i| ProfileSegment::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect::<Vec<_>>()
        };
        let b = create_extrude_profile(
            BodyId("hole".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring(0., 12.),
                holes: vec![ring(3., 9.)],
            },
            Vec3::new(0., 0., 4.),
            1e-9,
        )
        .unwrap();
        let s = section_body(
            &b,
            Plane {
                origin: Vec3::new(0., 0., 2.),
                ..Plane::xy()
            },
            1e-9,
        )
        .unwrap();
        assert_eq!(s.area_m2(), 108.);
        let h = run(
            &s,
            HatchDirection {
                direction: [3., 4.],
                spacing_m: 3.,
                phase_m: 1.5,
                cross: false,
            },
        )
        .unwrap();
        let expected = [
            ([75. / 8., 0.], [12., 3.5]),
            ([45. / 8., 0.], [63. / 8., 3.]),
            ([9., 4.5], [12., 8.5]),
            ([15. / 8., 0.], [33. / 8., 3.]),
            ([69. / 8., 9.], [87. / 8., 12.]),
            ([0., 2.5], [3., 6.5]),
            ([39. / 8., 9.], [57. / 8., 12.]),
            ([0., 7.5], [27. / 8., 12.]),
        ];
        assert_eq!(
            h.iter().map(|x| (x.start, x.end)).collect::<Vec<_>>(),
            expected
        );
        assert!(run(
            &s,
            HatchDirection {
                direction: [1., 1.],
                spacing_m: 3.,
                phase_m: 1.5,
                cross: false
            }
        )
        .is_err());
    }
}
