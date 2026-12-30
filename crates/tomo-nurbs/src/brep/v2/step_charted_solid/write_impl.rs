use super::*;
fn circ(w: &mut Writer, fr: Plane, r: f64) -> R<u64> {
    let ax = w.axis(fr)?;
    Ok(w.put(format!("CIRCLE('',#{ax},{})", real(r))))
}
fn support_out(w: &mut Writer, s: &Surface3D, level: bool,cubic:bool,roll:bool,axis_name:Option<&str>) -> R<u64> {
    match s {
        Surface3D::Plane { frame } => {
            let ax = if let Some(name) = axis_name {
                RigidPlacement::try_from(*frame)?;
                let o = w.triple("CARTESIAN_POINT", frame.origin)?;
                let z = w.triple("DIRECTION", frame.normal)?;
                let x = w.triple("DIRECTION", frame.x_axis)?;
                w.put(format!("AXIS2_PLACEMENT_3D({},#{o},#{z},#{x})", label(name)?))
            } else { w.axis(*frame)? };
            Ok(w.put(format!("PLANE('',#{ax})")))
        }
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            displacement,
        } => {
            let circle = circ(w, *frame, *radius)?;
            let mag = displacement.length();
            check(mag > 0. && mag.is_finite(), "zero or nonfinite extrusion")?;
            let ratios = w.triple("DIRECTION", *displacement)?;
            let axis = w.put(format!("VECTOR('',#{ratios},{})", real(mag)));
            Ok(w.put(format!("SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#{axis})")))
        }
        Surface3D::Torus { .. } | Surface3D::Cylinder { .. } | Surface3D::Sphere { .. } => {
            surface_entity(w, s, false, false, false)
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } if level => {
            // Exact cardinal charts can carry signed zero in their authored
            // axes. STEP stores directional ratios, not IEEE zero signs;
            // canonicalize just this new support to make re-export stable.
            let z = |x: f64| if x == 0. { 0. } else { x };
            let v = |p: Vec3| Vec3::new(z(p.x), z(p.y), z(p.z));
            let f = Plane {
                origin: v(apex_frame.origin),
                normal: v(apex_frame.normal),
                x_axis: v(apex_frame.x_axis),
                y_axis: v(apex_frame.y_axis),
            };
            surface_entity(
                w,
                &Surface3D::Cone {
                    apex_frame: f,
                    semi_angle: *semi_angle,
                },
                false,
                false,
                false,
            )
        }
        Surface3D::NurbsSurface { surface }
            if section_support(surface)
                || roof_support(surface)
                || (level && level_support(surface)) || (cubic && cubic_support(surface))
                || (roll && plane_archive::roll_support(surface)) =>
        {
            spline_entity(w, surface)
        }
        _ => Err(err("unrepresentable explicitly charted support")),
    }
}
fn put_pair(w: &mut Writer, p: [f64; 2]) -> u64 {
    w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(p[0]),
        real(p[1])
    ))
}
fn signed_arc(w: &mut Writer, base: u64, a: ParameterRange, rev: bool) -> R<u64> {
    check(
        a.min.is_finite() && a.max.is_finite() && a.max > a.min && a.max - a.min < TURN,
        "nonfinite or wrapping chart arc",
    )?;
    let (p, q) = if rev { (a.max, a.min) } else { (a.min, a.max) };
    Ok(w.put(format!(
        "TRIMMED_CURVE('',#{base},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),{},.PARAMETER.)",
        real(p),
        real(q),
        if rev { ".F." } else { ".T." }
    )))
}
pub(super) fn reverse(p: PCurve2D, roll: bool) -> R<PCurve2D> {
    let rational = roll && plane_archive::roll_trim(&p);
    Ok(match p {
        PCurve2D::Line { start, end, domain } => PCurve2D::Line {
            start: end,
            end: start,
            domain,
        },
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed: !reversed,
        },
        PCurve2D::NurbsCurve {
            degree,
            knots,
            mut control_points,
            domain,
        } if degree == 2
            && knots == [0., 0., 0., 1., 1., 1.]
            && domain == UNIT
            && control_points.len() == 3
            && (rational || control_points.iter().all(|p| p.weight == 1.)) =>
        {
            // Exact reversal on a full, clamped unit quadratic. No knot
            // arithmetic or approximation is necessary.
            control_points.reverse();
            PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            }
        }
        _ => return Err(err("unsupported directed 2D trim")),
    })
}
fn emit_uv(w: &mut Writer, p: PCurve2D, roll: bool) -> R<u64> {
    let rational = roll && plane_archive::roll_trim(&p);
    match p {
        PCurve2D::Line { start, end, domain } if domain == UNIT && start != end => {
            // A degree-1 clamped spline with two controls is exactly the directed
            // LINE on [0,1], including both authored endpoints at binary precision.
            let a = put_pair(w, start);
            let b = put_pair(w, end);
            Ok(w.put(format!("B_SPLINE_CURVE_WITH_KNOTS('',1,(#{a},#{b}),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.)")))
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let o = put_pair(w, center);
            let x = w.put("DIRECTION('',(1.,0.))");
            let f = w.put(format!("AXIS2_PLACEMENT_2D('',#{o},#{x})"));
            let c = w.put(format!("CIRCLE('',#{f},{})", real(radius)));
            if angles == (ParameterRange { min: 0., max: TURN }) && !reversed {
                Ok(c)
            } else {
                signed_arc(w, c, angles, reversed)
            }
        }
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } if degree == 2
            && knots == [0., 0., 0., 1., 1., 1.]
            && domain == UNIT
            && control_points.len() == 3
            && (rational || control_points.iter().all(|p| p.weight == 1.)) =>
        {
            let curve = crate::NurbsCurve::new(
                degree,
                knots,
                control_points
                    .into_iter()
                    .map(|p| {
                        crate::ControlPoint::new(
                            Vec3::new(p.position[0], p.position[1], 0.),
                            p.weight,
                        )
                    })
                    .collect(),
                false,
            )?;
            write_curve(w, &curve, true)
        }
        _ => Err(err(
            "only explicit finite line/arc or complete polynomial quadratic charts are certified",
        )),
    }
}
fn master(w: &mut Writer, e: &Edge,cubic:bool) -> R<u64> {
    match &e.curve {
        Curve3D::Line { start, end } if e.domain == UNIT => {
            let a = w.triple("CARTESIAN_POINT", *start)?;
            let b = w.triple("CARTESIAN_POINT", *end)?;
            let delta = *end - *start;
            let d = w.triple("DIRECTION", delta)?;
            let v = w.put(format!("VECTOR('',#{d},{})", real(delta.length())));
            let l = w.put(format!("LINE('',#{a},#{v})"));
            Ok(put_trimmed_line(w, l, a, b))
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if *angles == e.domain => {
            let c = circ(w, *frame, *radius)?;
            signed_arc(w, c, *angles, false)
        }
        Curve3D::Circle { frame, radius }
            if e.domain == (ParameterRange { min: 0., max: TURN }) && e.start == e.end =>
        {
            circ(w, *frame, *radius)
        }
        Curve3D::NurbsCurve { curve }
            if e.domain == UNIT
                && ((curve.degree == 2
                && curve.control_points.len() == 3
                && curve.knots == [0., 0., 0., 1., 1., 1.])
                || (cubic && cubic_curve(curve)))
                && !curve.closed =>
        {
            write_curve(w, curve, false)
        }
        _ => Err(err(
            "unsupported charted LINE, ARC, CIRCLE or full quadratic spline master",
        )),
    }
}
pub(super) fn write(body: &BrepBodyV2, schema: StepSchema, mode: WriteChart) -> R<String> {
    let direct_uv = mode == WriteChart::DirectCross;
    let annular = mode == WriteChart::CardinalAnnular;
    let archive = match mode { WriteChart::Authored(profile) => Some(profile), _ => None };
    let roll = archive == Some(plane_archive::Profile::ObliqueRoll);
    let void_plan = if annular && body.shells.len() == 2 {
        Some(sealed_box_void_writer::WriterPlan::prepare_nested_prism(body)?)
    } else {
        validate::validate(body, 1e-9)?;
        None
    };
    if annular {
        annular_planar::certify_records(body)?;
    }
    let cubic=closed_cubic_hint(body);
    if cubic{super::super::super::subd_limit::periodic::certificate(body,1e-9)?;}
    if archive.is_none() && planar_hint(body) {
        let translated = certify_planar(body)?;
        if direct_uv { check(!translated,"translated planar solids already use their direct-cross chart")?; }
    } else {
        check(!direct_uv,"direct-cross UV convention requires a certified planar shell")?;
    }
    if section_sweep_hint(body) {
        super::super::super::section_sweep::certificate(body, 1e-9)?;
    }
    let level = level_graph_hint(body);
    if level {
        certify_level_graph(body)?;
    }
    if body.coedges.iter().any(|c| quadratic_uv(&c.pcurve)) || roof_arrangement_hint(body) {
        check(
            roof_arrangement_hint(body),
            "quadratic chart outside certified roof arrangement",
        )?;
        super::super::super::boolean::height_partition::certificate(body, 1e-9)?;
    }
    check(
        void_plan.is_some() || matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer),
        "requires one closed material component",
    )?;
    // Void topology is written from its certified outward emission view;
    // ordinary bodies and the caller's inward native cavity are unchanged.
    let body = void_plan.as_ref().map_or(body, |plan| plan.body());
    let mut w = Writer {
        entities: vec![],
        affine_mm: false,
        integer_portal:false,
    };
    let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    let mut vs = HashMap::new();
    let mut fs = HashMap::new();
    let mut ps = BTreeMap::<EdgeId, Vec<(u64, u64)>>::new();
    for v in &body.vertices {
        let p = w.triple("CARTESIAN_POINT", v.position)?;
        vs.insert(
            &v.id,
            w.put(format!("VERTEX_POINT({},#{p})", label(&v.id.0)?)),
        );
    }
    let loops = body
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let co = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let mut surfaces = HashMap::new();
    let star=super::super::super::fillet::spherical_star::candidate(body);
    // STEP reconstructs the plane normal's signed zero from its axis. For
    // this new exact cardinal star profile canonicalize direction zero at
    // emission, not by mutating any geometry or prior exchange profile.
    let cz=|v:Vec3|Vec3::new(if v.x==0.{0.}else{v.x},if v.y==0.{0.}else{v.y},if v.z==0.{0.}else{v.z});
    let mut direct_count = 0;
    for f in &body.faces {
        let mut authored=f.surface.clone();
        if star {
            match &mut authored {
                Surface3D::Plane{frame}|Surface3D::Cylinder{frame,..}|Surface3D::Sphere{frame,..}=>{
                    frame.x_axis=cz(frame.x_axis);frame.y_axis=cz(frame.y_axis);frame.normal=cz(frame.normal);
                }
                _=>{}
            }
        }
        // Emit the convention only for a chart with independently witnessed
        // raw direct-cross basis and exact persisted endpoint projections.
        // All previously representable bodies use the unchanged first route.
        let marked = direct_uv && matches!(&authored, Surface3D::Plane { frame }
            if frame.normal.cross(frame.x_axis) == frame.y_axis
            && frame.x_axis.dot(frame.normal) == 0.
            && frame.y_axis.normalize() != frame.y_axis
            && authored_line_projection(body,f,*frame));
        direct_count += usize::from(marked);
        let authored_name = match (&authored, archive) {
            (Surface3D::Plane { frame }, Some(profile)) => Some(plane_archive::name(profile, *frame, f.domain)),
            _ => None,
        };
        let axis_name = if annular {
            Some(annular_planar::AXIS_NAME)
        } else {
            authored_name.as_deref().or(marked.then_some(DIRECT_CROSS_UV))
        };
        let surface = support_out(&mut w, &authored, level,cubic,roll,axis_name)?;
        surfaces.insert(&f.id, surface);
        for id in f.outer_loop.iter().chain(&f.inner_loops) {
            for cid in &loops
                .get(id)
                .ok_or_else(|| err("missing chart loop"))?
                .coedges
            {
                let c = co.get(cid).ok_or_else(|| err("missing chart use"))?;
                let curve = if c.orientation == Orientation::Forward {
                    c.pcurve.clone()
                } else {
                    reverse(c.pcurve.clone(), roll)?
                };
                let uv = emit_uv(&mut w, curve, roll)?;
                let rep = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{uv}),#{ctx})"));
                let chart = w.put(format!("PCURVE('',#{surface},#{rep})"));
                ps.entry(c.edge.clone()).or_default().push((chart, surface));
            }
        }
    }
    check(!direct_uv || direct_count > 0,"no independently witnessed direct-cross UV face")?;
    let mut es = HashMap::new();
    for e in &body.edges {
        let m = master(&mut w, e,cubic)?;
        let pc = ps.remove(&e.id).ok_or_else(|| err("detached curve"))?;
        check(pc.len() == 2, "closed edge needs two face-owned charts")?;
        let kind = if pc[0].1 == pc[1].1 {
            "SEAM_CURVE"
        } else {
            "SURFACE_CURVE"
        };
        let sc = w.put(format!(
            "{kind}('',#{m},({}),.CURVE_3D.)",
            refs(&[pc[0].0, pc[1].0])
        ));
        es.insert(
            &e.id,
            w.put(format!(
                "EDGE_CURVE({},#{},#{},#{sc},.T.)",
                label(&e.id.0)?,
                lookup(&vs, &e.start)?,
                lookup(&vs, &e.end)?
            )),
        );
    }
    let mut cs = HashMap::new();
    for c in &body.coedges {
        cs.insert(
            &c.id,
            w.put(format!(
                "ORIENTED_EDGE({},*,*,#{},{})",
                label(&c.id.0)?,
                lookup(&es, &c.edge)?,
                sense(c.orientation)
            )),
        );
    }
    let mut ls = HashMap::new();
    for l in &body.loops {
        let ci = l
            .coedges
            .iter()
            .map(|i| lookup(&cs, i))
            .collect::<R<Vec<_>>>()?;
        ls.insert(
            &l.id,
            w.put(format!("EDGE_LOOP({},({}))", label(&l.id.0)?, refs(&ci))),
        );
    }
    for f in &body.faces {
        let ol = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| err("missing outer loop"))?;
        let mut bounds = vec![w.put(format!("FACE_OUTER_BOUND('',#{},.T.)", lookup(&ls, ol)?))];
        for l in &f.inner_loops {
            bounds.push(w.put(format!("FACE_BOUND('',#{},.T.)", lookup(&ls, l)?)))
        }
        fs.insert(
            &f.id,
            w.put(format!(
                "ADVANCED_FACE({},({}),#{},{})",
                label(&f.id.0)?,
                refs(&bounds),
                lookup(&surfaces, &f.id)?,
                sense(f.orientation)
            )),
        );
    }
    let solid = if let Some(plan) = &void_plan {
        plan.emit(&mut w, &fs)?
    } else {
        let shell = &body.shells[0];
        let face_ids = shell
            .faces
            .iter()
            .map(|id| lookup(&fs, id))
            .collect::<R<Vec<_>>>()?;
        let sh = w.put(format!(
            "CLOSED_SHELL({},({}))",
            label(&shell.id.0)?,
            refs(&face_ids)
        ));
        w.put(format!("MANIFOLD_SOLID_BREP({},#{sh})", label(&body.id.0)?))
    };
    finish_file(body, schema, w, solid, false, false)
}
