//! Explicit standard-source geometry path; the strict native interchange
//! profile remains unchanged. IFC placements and dimensions are interpreted
//! in the source's declared length units, while directional ratios are not.
use super::*;
#[path = "import_geometry_analytic_profile.rs"]
mod analytic_profile;

fn finite(v: Vec3) -> R<Vec3> {
    [v.x, v.y, v.z]
        .into_iter()
        .all(f64::is_finite)
        .then_some(v)
        .ok_or_else(bad)
}
fn normalized(v: Vec3) -> R<Vec3> {
    finite(v)?;
    let m = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if m == 0. {
        return Err(bad());
    }
    let v = Vec3::new(v.x / m, v.y / m, v.z / m);
    finite(v.normalize())
}
fn axis3(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>, f: f64) -> R<Plane> {
    if matches!(v, V::Null) {
        return Ok(Plane::xy());
    }
    let a = row(d, rf(v)?, "IFCAXIS2PLACEMENT3D", 3, c)?;
    let origin = finite(vec3(coords::<3>(d, rf(&a[0])?, "IFCCARTESIANPOINT", c)?) * f)?;
    let z = if matches!(a[1], V::Null) {
        Vec3::unit_z()
    } else {
        normalized(vec3(coords::<3>(d, rf(&a[1])?, "IFCDIRECTION", c)?))?
    };
    let reference = if matches!(a[2], V::Null) {
        if z.cross(Vec3::unit_x()).length() <= T {
            Vec3::unit_y()
        } else {
            Vec3::unit_x()
        }
    } else {
        normalized(vec3(coords::<3>(d, rf(&a[2])?, "IFCDIRECTION", c)?))?
    };
    let x = normalized(reference - z * reference.dot(z))?;
    let y = normalized(z.cross(x))?;
    let frame = Plane {
        origin,
        x_axis: y.cross(z),
        y_axis: y,
        normal: z,
    };
    RigidPlacement::try_from(frame).map_err(|_| bad())?;
    Ok(frame)
}
fn axis2(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>, f: f64, base: Plane) -> R<Plane> {
    if matches!(v, V::Null) {
        return Ok(base);
    }
    let a = row(d, rf(v)?, "IFCAXIS2PLACEMENT2D", 2, c)?;
    let [u, v] = coords::<2>(d, rf(&a[0])?, "IFCCARTESIANPOINT", c)?;
    let [x, y] = if matches!(a[1], V::Null) {
        [1., 0.]
    } else {
        coords::<2>(d, rf(&a[1])?, "IFCDIRECTION", c)?
    };
    let uv = normalized(Vec3::new(x, y, 0.))?;
    let origin = finite(base.origin + base.x_axis * (u * f) + base.y_axis * (v * f))?;
    let x_axis = normalized(base.x_axis * uv.x + base.y_axis * uv.y)?;
    let frame = Plane {
        origin,
        x_axis,
        y_axis: base.normal.cross(x_axis),
        normal: base.normal,
    };
    RigidPlacement::try_from(frame).map_err(|_| bad())?;
    Ok(frame)
}
fn dimension(v: &V, f: f64) -> R<f64> {
    let x = num(v)? * f;
    if x.is_finite() && x > 0. {
        Ok(x)
    } else {
        Err(bad())
    }
}
/// Declared IFC plane-angle unit to radians. When a declared angular
/// unit is not supported, parameter trims do not silently default.
pub(crate) fn declared_angle_factor(d: &SpfDocument, project: Option<usize>) -> Option<f64> {
    let Some(p)=project.and_then(|id|d.rows.get(&id)).or_else(||d.rows.values().find(|r|r.keyword=="IFCPROJECT")) else {return Some(1.);};
    let mut used=BTreeSet::new();
    let a=row(d,rf(p.args.get(8)?).ok()?,"IFCUNITASSIGNMENT",1,&mut used).ok()?;
    let mut factor=None;
    for v in list(&a[0]).ok()? {
        let id=rf(v).ok()?;
        let r=d.rows.get(&id)?;
        if !r.args.get(1).is_some_and(|v|is_enum(v,"PLANEANGLEUNIT")) {continue;}
        if factor.is_some() {return None;}
        factor=Some(angle_unit(d,id,&mut used).ok()?);
    }
    Some(factor.unwrap_or(1.))
}

fn si_angle(d:&SpfDocument,id:usize,used:&mut BTreeSet<usize>)->R<f64>{
    let a=row(d,id,"IFCSIUNIT",4,used)?;
    if !matches!(a[0],V::Derived) || !is_enum(&a[1],"PLANEANGLEUNIT") || !is_enum(&a[3],"RADIAN") {return Err(bad());}
    match &a[2] {
        V::Null=>Ok(1.),
        V::Enum(p)=>Ok(match p.as_str(){
            "EXA"=>1e18,"PETA"=>1e15,"TERA"=>1e12,"GIGA"=>1e9,"MEGA"=>1e6,"KILO"=>1e3,
            "HECTO"=>1e2,"DECA"=>1e1,"DECI"=>1e-1,"CENTI"=>1e-2,"MILLI"=>1e-3,
            "MICRO"=>1e-6,"NANO"=>1e-9,"PICO"=>1e-12,"FEMTO"=>1e-15,"ATTO"=>1e-18,_=>return Err(bad()),
        }),
        _=>Err(bad()),
    }
}

pub(crate) fn angle_unit(d:&SpfDocument,id:usize,used:&mut BTreeSet<usize>)->R<f64>{
    if d.rows.get(&id).ok_or_else(bad)?.keyword=="IFCSIUNIT" {return si_angle(d,id,used);}
    let a=row(d,id,"IFCCONVERSIONBASEDUNIT",4,used)?;
    if !is_enum(&a[1],"PLANEANGLEUNIT") || !matches!(&a[2],V::String(_)) {return Err(bad());}
    let e=row(d,rf(&a[0])?,"IFCDIMENSIONALEXPONENTS",7,used)?;
    if !e.iter().all(|v|matches!(v,V::Integer(0))) {return Err(bad());}
    let m=row(d,rf(&a[3])?,"IFCMEASUREWITHUNIT",2,used)?;
    let V::Typed(t,values)=&m[0] else{return Err(bad());};
    let [v]=values.as_slice() else{return Err(bad());};
    if t!="IFCPLANEANGLEMEASURE" {return Err(bad());}
    let scale=num(v)?*si_angle(d,rf(&m[1])?,used)?;
    if scale.is_finite() && scale>0. {Ok(scale)} else {Err(bad())}
}

pub(super) fn swept_source(
    d: &SpfDocument,
    i: usize,
    frame: Plane,
    id: BodyId,
    c: &mut BTreeSet<usize>,
    f: f64,
    angle: Option<f64>,
) -> R<(BrepBodyV2, Ifc4GeometryKind)> {
    let a = row(d, i, "IFCEXTRUDEDAREASOLID", 4, c)?;
    let base = axis3(d, &a[1], c, f)?;
    let q = normalized(vec3(coords::<3>(d, rf(&a[2])?, "IFCDIRECTION", c)?))?;
    let direction = normalized(base.x_axis * q.x + base.y_axis * q.y + base.normal * q.z)?;
    let displacement = finite(direction * dimension(&a[3], f)?)?;
    let profile = rf(&a[0])?;
    let kind = d.rows.get(&profile).ok_or_else(bad)?.keyword.as_str();
    let (profile, outer, holes, geometry_kind) = match kind {
        "IFCRECTANGLEPROFILEDEF" => {
            let p = row(d, profile, kind, 5, c)?;
            if !is_enum(&p[0], "AREA") || !matches!(&p[1], V::Null | V::String(_)) {
                return Err(unsupported());
            }
            let plane = axis2(d, &p[2], c, f, base)?;
            let x = dimension(&p[3], f)? * 0.5;
            let y = dimension(&p[4], f)? * 0.5;
            let points = [[-x, -y], [x, -y], [x, y], [-x, y]];
            let outer = (0..4)
                .map(|j| ProfileSegment::Line {
                    start: points[j],
                    end: points[(j + 1) % 4],
                })
                .collect();
            (plane, outer, vec![], Ifc4GeometryKind::ExtrudedRectangle)
        }
        "IFCCIRCLEPROFILEDEF" => {
            let p = row(d, profile, kind, 4, c)?;
            if !is_enum(&p[0], "AREA") || !matches!(&p[1], V::Null | V::String(_)) {
                return Err(unsupported());
            }
            let plane = axis2(d, &p[2], c, f, base)?;
            let radius = dimension(&p[3], f)?;
            let outer = vec![ProfileSegment::Arc {
                center: [0., 0.],
                radius,
                start_angle: 0.,
                sweep_angle: std::f64::consts::TAU,
            }];
            (plane, outer, vec![], Ifc4GeometryKind::ExtrudedCircle)
        }
        "IFCARBITRARYCLOSEDPROFILEDEF" | "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
            let (outer,holes)=analytic_profile::read_profile(d,profile,c,f,angle)?;
            (base,outer,holes,Ifc4GeometryKind::ExtrudedProfile)
        }
        _ => return Err(unsupported()),
    };
    let mut body = create_extrude_profile(
        id,
        &PlanarProfile {
            frame: profile,
            outer,
            holes,
        },
        displacement,
        T,
    )
    .map_err(|_| unsupported())?;
    // Native local edges/planes already contain the profile's exact offset.
    // Keep the product frame separately (opening/filling ownership depends
    // on the source's actual IfcLocalPlacement, not the profile centroid).
    body.placement = RigidPlacement::try_from(frame).map_err(|_| bad())?;
    Ok((body, geometry_kind))
}

fn auxiliary_polyline(d: &SpfDocument, a: &[V], c: &mut BTreeSet<usize>, f: f64) -> R<()> {
    if !matches!(&a[1],V::String(s) if s=="Axis" || s=="FootPrint" || s=="Reference")
        || !matches!(&a[2],V::String(s) if s=="Curve2D" || s=="Curve3D")
    {
        return Err(unsupported());
    }
    let dim = if is_str(&a[2], "Curve2D") { 2 } else { 3 };
    for item in list(&a[3])? {
        let p = row(d, rf(item)?, "IFCPOLYLINE", 1, c)?;
        let points = list(&p[0])?;
        if points.len() < 2 {
            return Err(bad());
        }
        let mut previous = None;
        for point in points {
            let id = rf(point)?;
            let q = if dim == 2 {
                let [x, y] = coords::<2>(d, id, "IFCCARTESIANPOINT", c)?;
                Vec3::new(x, y, 0.)
            } else {
                vec3(coords::<3>(d, id, "IFCCARTESIANPOINT", c)?)
            };
            let q = finite(q * f)?;
            if previous == Some(q) {
                return Err(bad());
            }
            previous = Some(q);
        }
    }
    if list(&a[3])?.is_empty() {
        return Err(bad());
    }
    Ok(())
}

/// Read exactly one actual Body and recognized, validated non-material
/// auxiliary geometry. Does not turn axes or reference lines into solids.
#[cfg(test)]
pub(crate) fn decode_body_local_source(
    d: &SpfDocument, representation: usize, frame: Plane, id: BodyId,
    consumed: &mut BTreeSet<usize>, factor: f64, contexts: &BTreeSet<usize>,
) -> R<(BrepBodyV2, Ifc4GeometryKind, usize)> {
    decode_body_local_source_with_angle(d,representation,frame,id,consumed,factor,contexts,declared_angle_factor(d,None))
}

pub(crate) fn decode_body_local_source_with_angle(
    d: &SpfDocument,
    representation: usize,
    frame: Plane,
    id: BodyId,
    consumed: &mut BTreeSet<usize>,
    factor: f64,
    contexts: &BTreeSet<usize>,
    angle: Option<f64>,
) -> R<(BrepBodyV2, Ifc4GeometryKind, usize)> {
    if !factor.is_finite() || factor <= 0. {
        return Err(bad());
    }
    let mut c = BTreeSet::new();
    let p = row(d, representation, "IFCPRODUCTDEFINITIONSHAPE", 3, &mut c)?;
    if !matches!(&p[0], V::Null | V::String(_)) || !matches!(&p[1], V::Null | V::String(_)) {
        return Err(bad());
    }
    let mut body = None;
    for rep in list(&p[2])? {
        let shape_row = rf(rep)?;
        let a = row(d, shape_row, "IFCSHAPEREPRESENTATION", 4, &mut c)?;
        if !contexts.contains(&rf(&a[0])?) {
            return Err(bad());
        }
        if is_str(&a[1], "Body") {
            if body.replace((shape_row, a)).is_some() {
                return Err(unsupported());
            }
        } else {
            auxiliary_polyline(d, a, &mut c, factor)?;
        }
    }
    let (shape_row, a) = body.ok_or_else(unsupported)?;
    let solid = one(&a[3])?;
    let output = if is_str(&a[2], "SweptSolid") {
        swept_source(d, solid, frame, id, &mut c, factor, angle)?
    } else if is_str(&a[2], "Brep") {
        (
            faceted_workbench(d, solid, frame, id, &mut c, factor)?,
            Ifc4GeometryKind::FacetedBrep,
        )
    } else if is_str(&a[2], "CSG") {
        let csg = row(d, solid, "IFCCSGSOLID", 1, &mut c)?;
        let s = row(d, rf(&csg[0])?, "IFCSPHERE", 2, &mut c)?;
        let local = axis3(d, &s[0], &mut c, factor)?;
        // Existing native sphere has canonical local centre; no invented
        // representation for a non-origin sphere is required here.
        if local.origin != Vec3::zero() {
            return Err(unsupported());
        }
        let radius = dimension(&s[1], factor)?;
        let pose = RigidPlacement::try_from(frame).map_err(|_| bad())?;
        (
            primitives::create_sphere(id, pose, radius).map_err(|_| unsupported())?,
            Ifc4GeometryKind::Sphere,
        )
    } else if factor == 1. && is_str(&a[2], "AdvancedBrep") {
        (
            advanced(d, solid, frame, id, &mut c)?,
            Ifc4GeometryKind::AdvancedBrep,
        )
    } else {
        return Err(unsupported());
    };
    certify_native_body(&output)?;
    // Reusable pure geometry references (coordinates, direction ratios,
    // axes and reusable profiles) may legally belong to multiple products.
    // Never tolerate duplicate ownership of live material product/shape rows.
    for n in c.intersection(consumed) {
        let k = d.rows.get(n).ok_or_else(bad)?.keyword.as_str();
        if !matches!(
            k,
            "IFCCARTESIANPOINT"
                | "IFCDIRECTION"
                | "IFCAXIS2PLACEMENT2D"
                | "IFCAXIS2PLACEMENT3D"
                | "IFCRECTANGLEPROFILEDEF"
                | "IFCCIRCLEPROFILEDEF"
                | "IFCARBITRARYCLOSEDPROFILEDEF"
                | "IFCARBITRARYPROFILEDEFWITHVOIDS"
                | "IFCPOLYLINE"
                | "IFCCIRCLE"
                | "IFCTRIMMEDCURVE"
                | "IFCCOMPOSITECURVE"
                | "IFCCOMPOSITECURVESEGMENT"
        ) {
            return Err(bad());
        }
    }
    consumed.extend(c);
    Ok((output.0, output.1, shape_row))
}

#[cfg(test)]
mod tests {
    use super::super::super::{read_spf::parse_spf, spf::Spf};
    use super::*;
    #[test]
    fn standard_offset_wall_and_axis_in_mm_or_metres_are_actual_native_geometry() {
        for factor in [1., 0.001] {
            let mut w = Spf::new();
            let o = w.entity("IFCCARTESIANPOINT", "(0.,0.,0.)").unwrap();
            let axis3 = w.entity("IFCAXIS2PLACEMENT3D", format!("{o},$,$")).unwrap();
            let ctx = w
                .entity(
                    "IFCGEOMETRICREPRESENTATIONCONTEXT",
                    format!("$,'Model',3,1.E-9,{axis3},$"),
                )
                .unwrap();
            let p = w
                .entity(
                    "IFCCARTESIANPOINT",
                    format!("({:.6},{:.6})", 2.5 / factor, 0.1 / factor),
                )
                .unwrap();
            let axis2 = w.entity("IFCAXIS2PLACEMENT2D", format!("{p},$")).unwrap();
            let profile = w
                .entity(
                    "IFCRECTANGLEPROFILEDEF",
                    format!(
                        ".AREA.,'Wall section',{axis2},{:.6},{:.6}",
                        5. / factor,
                        0.2 / factor
                    ),
                )
                .unwrap();
            let z = w.entity("IFCDIRECTION", "(0.,0.,1.)").unwrap();
            let end = w
                .entity("IFCCARTESIANPOINT", format!("({:.6},0.,0.)", 5. / factor))
                .unwrap();
            let axis = w.entity("IFCPOLYLINE", format!("({o},{end})")).unwrap();
            let aux = w
                .entity(
                    "IFCSHAPEREPRESENTATION",
                    format!("{ctx},'Axis','Curve3D',({axis})"),
                )
                .unwrap();
            let make_body = |w: &mut Spf| {
                let swept = w
                    .entity(
                        "IFCEXTRUDEDAREASOLID",
                        format!("{profile},{axis3},{z},{:.6}", 3. / factor),
                    )
                    .unwrap();
                w.entity(
                    "IFCSHAPEREPRESENTATION",
                    format!("{ctx},'Body','SweptSolid',({swept})"),
                )
                .unwrap()
            };
            let body = make_body(&mut w);
            let shape = w
                .entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({aux},{body})"))
                .unwrap();
            let body2 = make_body(&mut w);
            let shape2 = w
                .entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({body2})"))
                .unwrap();
            let d = parse_spf(&w.finish()).unwrap();
            let contexts = BTreeSet::from([ctx.row()]);
            let mut used = BTreeSet::new();
            let frame = Plane {
                origin: Vec3::new(10., 20., 3.),
                ..Plane::xy()
            };
            let (b, k, r) = decode_body_local_source(
                &d,
                shape.row(),
                frame,
                BodyId("wall".into()),
                &mut used,
                factor,
                &contexts,
            )
            .unwrap();
            assert_eq!(r, body.row());
            assert_eq!(k, Ifc4GeometryKind::ExtrudedRectangle);
            assert_eq!(b.placement.frame(), frame);
            let m = measure::measure(&b).unwrap();
            assert!(
                (m.bounds.min - Vec3::new(10., 20., 3.)).length() < 1e-8,
                "{m:?}"
            );
            assert!(
                (m.bounds.max - Vec3::new(15., 20.2, 6.)).length() < 1e-8,
                "{m:?}"
            );
            assert!((m.volume - 3.).abs() < 1e-8);
            assert!(used.contains(&axis.row()));
            assert!(decode_body_local_source(
                &d,
                shape2.row(),
                frame,
                BodyId("second-wall".into()),
                &mut used,
                factor,
                &contexts
            )
            .is_ok());
            assert!(decode_body_mode(
                &d,
                shape.row(),
                frame,
                BodyId("strict".into()),
                &mut BTreeSet::new(),
                false
            )
            .is_err());
            let mut malformed = d.clone();
            malformed.rows.get_mut(&aux.row()).unwrap().args[3] = V::List(vec![V::Ref(z.row())]);
            assert!(decode_body_local_source(
                &malformed,
                shape.row(),
                frame,
                BodyId("bad".into()),
                &mut BTreeSet::new(),
                factor,
                &contexts
            )
            .is_err());
        }
    }
}
