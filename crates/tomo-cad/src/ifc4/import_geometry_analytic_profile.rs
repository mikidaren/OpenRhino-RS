//! Local-file analytic line/circle profile reconstruction in SI units.
//! IFC placements and trims are retained as true native Arc segments.
use super::*;
use std::f64::consts::TAU;

fn point(d: &SpfDocument, v: &V, used: &mut BTreeSet<usize>, f: f64) -> R<[f64; 2]> {
    let p = coords::<2>(d, rf(v)?, "IFCCARTESIANPOINT", used)?.map(|x| x * f);
    if p.into_iter().all(f64::is_finite) {
        Ok(p)
    } else {
        Err(bad())
    }
}

fn polyline(
    d: &SpfDocument,
    id: usize,
    used: &mut BTreeSet<usize>,
    f: f64,
) -> R<Vec<ProfileSegment>> {
    let a = row(d, id, "IFCPOLYLINE", 1, used)?;
    let p = list(&a[0])?
        .iter()
        .map(|x| point(d, x, used, f))
        .collect::<R<Vec<_>>>()?;
    if p.len() < 2 {
        return Err(bad());
    }
    Ok(p.windows(2)
        .map(|w| ProfileSegment::Line {
            start: w[0],
            end: w[1],
        })
        .collect())
}

fn circle(d: &SpfDocument, id: usize, used: &mut BTreeSet<usize>, f: f64) -> R<(Plane, f64)> {
    let a = row(d, id, "IFCCIRCLE", 2, used)?;
    if matches!(a[0], V::Null) {
        return Err(bad());
    }
    Ok((axis2(d, &a[0], used, f, Plane::xy())?, dimension(&a[1], f)?))
}

fn logical(v: &V) -> R<bool> {
    if is_enum(v, "T") {
        Ok(true)
    } else if is_enum(v, "F") {
        Ok(false)
    } else {
        Err(bad())
    }
}

fn trim_angle(
    d: &SpfDocument,
    v: &V,
    used: &mut BTreeSet<usize>,
    f: f64,
    frame: Plane,
    radius: f64,
    master: &V,
    angle_factor: Option<f64>,
) -> R<f64> {
    let mut parameter = None;
    let mut cartesian = None;
    for item in list(v)? {
        match item {
            V::Typed(name, values) if name == "IFCPARAMETERVALUE" && parameter.is_none() => {
                let [v] = values.as_slice() else {
                    return Err(bad());
                };
                parameter = Some(num(v)? * angle_factor.ok_or_else(unsupported)?);
            }
            V::Ref(_) if cartesian.is_none() => {
                let [x, y] = point(d, item, used, f)?;
                let p = Vec3::new(x, y, 0.) - frame.origin;
                let (u, v) = (p.dot(frame.x_axis), p.dot(frame.y_axis));
                if (u.hypot(v) - radius).abs() > T {
                    return Err(bad());
                }
                cartesian = Some(v.atan2(u));
            }
            _ => return Err(bad()),
        }
    }
    if let (Some(a), Some(b)) = (parameter, cartesian) {
        if (a.sin() - b.sin()).hypot(a.cos() - b.cos()) * radius > T {
            return Err(bad());
        }
    }
    let result = if is_enum(master, "CARTESIAN") {
        cartesian.or(parameter)
    } else if is_enum(master, "PARAMETER") || is_enum(master, "UNSPECIFIED") {
        parameter.or(cartesian)
    } else {
        return Err(bad());
    };
    result.filter(|v| v.is_finite()).ok_or_else(bad)
}

fn trimmed_circle(
    d: &SpfDocument,
    id: usize,
    used: &mut BTreeSet<usize>,
    f: f64,
    angle_factor: Option<f64>,
) -> R<ProfileSegment> {
    let a = row(d, id, "IFCTRIMMEDCURVE", 5, used)?;
    let (frame, radius) = circle(d, rf(&a[0])?, used, f)?;
    let start = trim_angle(d, &a[1], used, f, frame, radius, &a[4], angle_factor)?;
    let end = trim_angle(d, &a[2], used, f, frame, radius, &a[4], angle_factor)?;
    let sweep = if logical(&a[3])? {
        (end - start).rem_euclid(TAU)
    } else {
        -(start - end).rem_euclid(TAU)
    };
    if !sweep.is_finite() || sweep.abs() * radius <= T || (TAU - sweep.abs()) * radius <= T {
        return Err(bad());
    }
    Ok(ProfileSegment::Arc {
        center: [frame.origin.x, frame.origin.y],
        radius,
        start_angle: (frame.x_axis.y.atan2(frame.x_axis.x) + start).rem_euclid(TAU),
        sweep_angle: sweep,
    })
}

fn reverse(s: ProfileSegment) -> ProfileSegment {
    match s {
        ProfileSegment::Line { start, end } => ProfileSegment::Line {
            start: end,
            end: start,
        },
        ProfileSegment::Arc {
            center,
            radius,
            start_angle,
            sweep_angle,
        } => ProfileSegment::Arc {
            center,
            radius,
            start_angle: start_angle + sweep_angle,
            sweep_angle: -sweep_angle,
        },
    }
}

fn primitive(
    d: &SpfDocument,
    id: usize,
    used: &mut BTreeSet<usize>,
    f: f64,
    angle: Option<f64>,
) -> R<Vec<ProfileSegment>> {
    match d.rows.get(&id).ok_or_else(bad)?.keyword.as_str() {
        "IFCPOLYLINE" => polyline(d, id, used, f),
        "IFCTRIMMEDCURVE" => Ok(vec![trimmed_circle(d, id, used, f, angle)?]),
        "IFCCIRCLE" => {
            let (frame, radius) = circle(d, id, used, f)?;
            Ok(vec![ProfileSegment::Arc {
                center: [frame.origin.x, frame.origin.y],
                radius,
                start_angle: frame.x_axis.y.atan2(frame.x_axis.x),
                sweep_angle: TAU,
            }])
        }
        _ => Err(unsupported()),
    }
}

fn ring(
    d: &SpfDocument,
    id: usize,
    used: &mut BTreeSet<usize>,
    f: f64,
    angle: Option<f64>,
) -> R<Vec<ProfileSegment>> {
    if d.rows.get(&id).ok_or_else(bad)?.keyword != "IFCCOMPOSITECURVE" {
        return primitive(d, id, used, f, angle);
    }
    let a = row(d, id, "IFCCOMPOSITECURVE", 2, used)?;
    if !is_enum(&a[1], "F") && !is_enum(&a[1], "U") {
        return Err(bad());
    }
    let mut result = Vec::new();
    for v in list(&a[0])? {
        let x = row(d, rf(v)?, "IFCCOMPOSITECURVESEGMENT", 3, used)?;
        if ![
            "CONTINUOUS",
            "CONTSAMEGRADIENT",
            "CONTSAMEGRADIENTSAMECURVATURE",
            "DISCONTINUOUS",
        ]
        .into_iter()
        .any(|n| is_enum(&x[0], n))
        {
            return Err(bad());
        }
        let mut child = primitive(d, rf(&x[2])?, used, f, angle)?;
        if !logical(&x[1])? {
            child.reverse();
            child.iter_mut().for_each(|s| *s = reverse(*s));
        }
        result.extend(child);
    }
    if result.is_empty() {
        return Err(bad());
    }
    Ok(result)
}

pub(super) fn read_profile(
    d: &SpfDocument,
    id: usize,
    used: &mut BTreeSet<usize>,
    f: f64,
    angle: Option<f64>,
) -> R<(Vec<ProfileSegment>, Vec<Vec<ProfileSegment>>)> {
    let key = d.rows.get(&id).ok_or_else(bad)?.keyword.as_str();
    let a = row(
        d,
        id,
        key,
        if key == "IFCARBITRARYPROFILEDEFWITHVOIDS" {
            4
        } else {
            3
        },
        used,
    )?;
    if !is_enum(&a[0], "AREA") || !matches!(a[1], V::Null | V::String(_)) {
        return Err(bad());
    }
    let outer = ring(d, rf(&a[2])?, used, f, angle)?;
    let holes = if let Some(v) = a.get(3) {
        let h = list(v)?;
        if h.is_empty() {
            return Err(bad());
        }
        h.iter()
            .map(|v| ring(d, rf(v)?, used, f, angle))
            .collect::<R<Vec<_>>>()?
    } else {
        vec![]
    };
    Ok((outer, holes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ifc4::read_spf::parse_spf;
    fn fixture(rows: &str) -> SpfDocument {
        parse_spf(&format!("ISO-10303-21;HEADER;FILE_DESCRIPTION(('ViewDefinition[DesignTransferView]'),'2;1');FILE_NAME('profile','2026-01-01T00:00:00',('TOMO'),('TOMO'),'fixture','TOMO','');FILE_SCHEMA(('IFC4'));ENDSEC;DATA;{rows}ENDSEC;END-ISO-10303-21;")).unwrap()
    }

    const QUARTER: &str = r#"
#1=IFCCARTESIANPOINT((0.,0.));#2=IFCAXIS2PLACEMENT2D(#1,$);
#3=IFCCIRCLE(#2,2000.);#4=IFCCIRCLE(#2,1500.);
#5=IFCTRIMMEDCURVE(#3,(IFCPARAMETERVALUE(0.)),(IFCPARAMETERVALUE(1570.7963267948966)),.T.,.PARAMETER.);
#6=IFCTRIMMEDCURVE(#4,(IFCPARAMETERVALUE(1570.7963267948966)),(IFCPARAMETERVALUE(0.)),.F.,.PARAMETER.);
#7=IFCCARTESIANPOINT((0.,2000.));#8=IFCCARTESIANPOINT((0.,1500.));
#9=IFCCARTESIANPOINT((1500.,0.));#10=IFCCARTESIANPOINT((2000.,0.));
#11=IFCPOLYLINE((#7,#8));#12=IFCPOLYLINE((#9,#10));
#13=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#5);
#14=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#11);
#15=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#6);
#16=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#12);
#17=IFCCOMPOSITECURVE((#13,#14,#15,#16),.F.);
#18=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#17);
#19=IFCDIRECTION((0.,0.,1.));
#20=IFCEXTRUDEDAREASOLID(#18,$,#19,3000.);
#21=IFCSIUNIT(*,.PLANEANGLEUNIT.,.MILLI.,.RADIAN.);
#22=IFCUNITASSIGNMENT((#21));
#23=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(),#22);
"#;

    #[test]
    fn real_quarter_profile_with_millimetres_and_milliradian_clockwise_inner_arc() {
        let d = fixture(QUARTER);
        let angle = declared_angle_factor(&d, Some(23));
        assert_eq!(angle, Some(0.001));
        let (body, kind) = swept_source(
            &d,
            20,
            Plane::xy(),
            BodyId("sector".into()),
            &mut BTreeSet::new(),
            0.001,
            angle,
        )
        .unwrap();
        assert_eq!(kind, Ifc4GeometryKind::ExtrudedProfile);
        assert_eq!(
            body.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                .count(),
            4
        );
        assert!(
            (measure::measure(&body).unwrap().volume
                - std::f64::consts::FRAC_PI_4 * (4. - 2.25) * 3.)
                .abs()
                < 1e-8
        );
    }

    #[test]
    fn untrimmed_circular_void_retains_real_annular_material() {
        let d=fixture("#1=IFCCARTESIANPOINT((0.,0.));#2=IFCAXIS2PLACEMENT2D(#1,$);#3=IFCCIRCLE(#2,2.);#4=IFCCIRCLE(#2,1.5);#5=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#3,(#4));#6=IFCDIRECTION((0.,0.,1.));#7=IFCEXTRUDEDAREASOLID(#5,$,#6,3.);");
        let (body, kind) = swept_source(
            &d,
            7,
            Plane::xy(),
            BodyId("annulus".into()),
            &mut BTreeSet::new(),
            1.,
            Some(1.),
        )
        .unwrap();
        assert_eq!(kind, Ifc4GeometryKind::ExtrudedProfile);
        assert!(
            (measure::measure(&body).unwrap().volume - std::f64::consts::PI * (4. - 2.25) * 3.)
                .abs()
                < 1e-8
        );
    }

    #[test]
    fn actual_degree_measure_with_unit_converts_and_consumes_records() {
        let d=fixture("#1=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);#2=IFCDIMENSIONALEXPONENTS(0,0,0,0,0,0,0);#3=IFCMEASUREWITHUNIT(IFCPLANEANGLEMEASURE(1.7453292519943295E-2),#1);#4=IFCCONVERSIONBASEDUNIT(#2,.PLANEANGLEUNIT.,'DEGREE',#3);");
        let mut u = BTreeSet::new();
        let f = angle_unit(&d, 4, &mut u).unwrap();
        assert!((90. * f - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(u, BTreeSet::from([1, 2, 3, 4]));
    }
}
