use super::*;

/// Write an exact, single-body STEP file or refuse it. The planar profile
/// accepts a tight UV box and straight unit-parameter edge/UV trims. Curved
/// primitives use analytic supports, circles and exact directed periodic trims.
/// Eligible spline patches preserve control nets, weights, knots and natural boundaries. A
/// postcondition checks all IDs, trims, geometry, order, and twin relationships
/// against the newly emitted entity graph before returning bytes.
pub fn write_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    check(!crate::brep::v2::native_subd::candidate(body),"Convert SubD limit geometry to native NURBS before STEP export.")?;
    check(!crate::brep::v2::section_sweep::factored(body),
        "This STEP profile cannot retain a factored SectionSweep's exact non-Cartesian masters.")?;
    match write_original_step(body, schema) {
        Ok(text) => Ok(text),
        Err(original) => match charted_solid::write_archive_if_supported(body, schema) {
            Some(result) => {
                let text = result?;
                check(read_step(&text)? == *body, "authored chart archive must preserve every native record")?;
                Ok(text)
            }
            None => Err(original),
        },
    }
}

fn write_original_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    let s = encode_step(body, schema)?;
    let rebuilt = read_step(&s)?;
    if &rebuilt != body && (charted_solid::planar_hint(body)||charted_solid::oblique_round_hint(body)) {
        let explicit=charted_solid::write(body,schema)?;
        if read_step(&explicit)? == *body { return Ok(explicit); }
        if charted_solid::planar_hint(body) {
            // Opt in to a legal named axis convention only after proving the
            // original charted representation cannot preserve every record.
            // The reader independently verifies every marked UV endpoint.
            if let Ok(direct) = charted_solid::write_direct_cross(body,schema) {
                if read_step(&direct).is_ok_and(|cold| cold == *body) {
                    return Ok(direct);
                }
            }
        }
        return Err(err("explicit charted STEP must preserve every native record"));
    }
    if rebuilt!=*body {
        // Keep the original metre/native write route byte-for-byte for all
        // bodies it already represents. Only the narrow cutter-certified
        // whole-mm portal can use the explicitly declared standard SI profile.
        if let Ok(grid)=cardinal_portal_mm::into_integer(body) {
            let explicit=encode_step_domain(&grid,schema,true)?;
            check(read_step(&explicit)?==*body,"whole-mm portal STEP must preserve every native record")?;
            return Ok(explicit);
        }
        if charted_solid::annular_planar_hint(body) {
            let explicit = charted_solid::write_annular_planar(body, schema)?;
            check(
                read_step(&explicit)? == *body,
                "explicit cardinal planar STEP must preserve every native record",
            )?;
            return Ok(explicit);
        }
    }
    check(&rebuilt == body,
        "persistent IDs, curve parameters, placement or trims cannot be represented losslessly in this STEP profile")?;
    Ok(s)
}
// The validated apex cone's collapsed v=0 side has no model edge. Persist
// two axial charts on its one actual generator, and conical/planar charts
// on its one actual circular rim. No chart is created from face order.
pub(super) fn write_apex_cone_charts<'a>(
    w: &mut Writer,
    body: &'a BrepBodyV2,
    surfaces: &mut HashMap<&'a FaceId, u64>,
    edge_pcs: &mut HashMap<&'a EdgeId, Vec<u64>>,
) -> R<Option<EdgeId>> {
    let ([shell], [a, b]) = (body.shells.as_slice(), body.faces.as_slice()) else {
        return Ok(None);
    };
    let (skin, cap) = match (&a.surface, &b.surface) {
        (Surface3D::Cone { .. }, Surface3D::Plane { .. }) => (a, b),
        (Surface3D::Plane { .. }, Surface3D::Cone { .. }) => (b, a),
        _ => return Ok(None),
    };
    if shell.kind != ShellKind::Outer
        || (
            body.vertices.len(),
            body.edges.len(),
            body.loops.len(),
            body.coedges.len(),
        ) != (2, 2, 2, 4)
        || skin.domain.u.min != 0.
        || skin.domain.u.max != TURN
        || skin.domain.v.min != 0.
    {
        return Ok(None);
    }
    super::super::validate::validate(body, 1e-9)?;
    let ctx = w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    let mut seam: Option<&EdgeId> = None;
    let mut rim: Option<&EdgeId> = None;
    for f in [skin, cap] {
        let on_cone = f.id == skin.id;
        let support = surface_entity(w, &f.surface, false, false, false)?;
        surfaces.insert(&f.id, support);
        let l = body
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .ok_or_else(|| err("missing cone face loop"))?;
        for id in &l.coedges {
            let c = body
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| err("missing cone coedge"))?;
            let e = body
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| err("missing cone edge"))?;
            check(
                trim(&f.surface, e, c.orientation, f.orientation)? == c.pcurve,
                "cone chart cannot be represented without changing the native trim",
            )?;
            let item = match (&c.pcurve, &e.curve, on_cone) {
                (PCurve2D::Line { start, end, domain }, edge, true) => {
                    check(*domain == UNIT, "foreign conical chart parameter domain")?;
                    let (p, q) = if c.orientation == Orientation::Forward {
                        (*start, *end)
                    } else {
                        (*end, *start)
                    };
                    let (axis, expected) = match edge {
                        Curve3D::Line { .. } => {
                            check(
                                p[0] == q[0] && p[1] == 0. && q[1] == skin.domain.v.max,
                                "invalid conical seam chart",
                            )?;
                            ("0.,1.", &mut seam)
                        }
                        Curve3D::Circle { .. } => {
                            check(
                                p[0] == 0. && q[0] == TURN && p[1] == q[1],
                                "invalid conical rim chart",
                            )?;
                            ("1.,0.", &mut rim)
                        }
                        _ => return Err(err("unsupported cone boundary support")),
                    };
                    check(
                        (*expected).is_none_or(|id| id == &e.id),
                        "inconsistent cone edge ownership",
                    )?;
                    *expected = Some(&e.id);
                    // V is axial length in the writer's metre context. The
                    // 2D parameter curve is an unbounded positive unit LINE;
                    // the actual 3D edge and cap determine its finite domain.
                    let pt = w.put(format!(
                        "CARTESIAN_POINT('',({},{}))",
                        real(p[0]),
                        real(p[1])
                    ));
                    let direction = w.put(format!("DIRECTION('',({axis}))"));
                    let vector = w.put(format!("VECTOR('',#{direction},1.)"));
                    w.put(format!("LINE('',#{pt},#{vector})"))
                }
                (PCurve2D::Arc { center, radius, .. }, Curve3D::Circle { .. }, false) => {
                    check(rim == Some(&e.id), "cone cap does not own the conical rim")?;
                    let pt = w.put(format!(
                        "CARTESIAN_POINT('',({},{}))",
                        real(center[0]),
                        real(center[1])
                    ));
                    let direction = w.put("DIRECTION('',(1.,0.))");
                    let frame = w.put(format!("AXIS2_PLACEMENT_2D('',#{pt},#{direction})"));
                    w.put(format!("CIRCLE('',#{frame},{})", real(*radius)))
                }
                _ => return Err(err("unsupported cone chart ownership")),
            };
            let def = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{item}),#{ctx})"));
            let chart = w.put(format!("PCURVE('',#{support},#{def})"));
            edge_pcs.entry(&e.id).or_default().push(chart);
        }
    }
    let seam = seam.ok_or_else(|| err("missing conical seam"))?;
    let rim = rim.ok_or_else(|| err("missing conical rim"))?;
    check(
        seam != rim
            && [seam, rim]
                .into_iter()
                .all(|id| edge_pcs.get(id).is_some_and(|p| p.len() == 2)),
        "cone seam and rim each require two actual chart uses",
    )?;
    Ok(Some((*seam).clone()))
}

pub(super) fn encode_step(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    encode_step_domain(body,schema,false)
}
fn encode_step_domain(body:&BrepBodyV2,schema:StepSchema,cardinal_mm:bool)->R<String>{
    if charted_solid::body_candidate(body) {
        check(!cardinal_mm,"whole-mm portal cannot take charted fallback")?;
        return charted_solid::write(body, schema);
    }

    let void_plan = if nested_line_prism_void::candidate(body) {
        Some(sealed_box_void_writer::WriterPlan::prepare_nested_prism(body)?)
    } else if convex_void::candidate(body) {
        // Oblique convex solids can have the same topology counts as a legacy
        // cardinal profile. Select the support-based route before that gate.
        Some(sealed_box_void_writer::WriterPlan::from_certified_body(
            body,
            convex_void::certify_native(body)?,
        )?)
    } else if sealed_u_void_writer::candidate(body) {
        Some(sealed_u_void_writer::prepare(body)?)
    } else if body.shells.len() == 2 {
        Some(sealed_box_void_writer::WriterPlan::prepare(body)?)
    } else {
        None
    };
    // The cavity's base CLOSED_SHELL points outward in STEP. Except for
    // that emission view, all original body records remain untouched.
    let body = void_plan.as_ref().map_or(body, |plan| plan.body());
    let shell = if let Some(plan) = &void_plan {
        plan.outer()
    } else {
        let [shell] = &body.shells[..] else {
            return Err(err("exactly one outer shell required"));
        };
        check(shell.kind != ShellKind::Void, "void shell")?;
        shell
    };
    let open = shell.kind == ShellKind::Open;
    let has_arc = body
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::Arc { .. }));
    let swept = body
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .count();
    let wedge = !open
        && body.faces.len() == 5
        && swept == 1
        && body.faces.iter().all(|f| f.inner_loops.is_empty());
    // Count is only a bounded candidate check. The indexed topology
    // certificate pairs each bore's half-walls, shared rails and cap loops.
    use super::super::step_round_void_cert::{round_void_profile, MAX_ROUND_VOID_HOLES};
    let round_void = (2..=2 * MAX_ROUND_VOID_HOLES).contains(&swept)
        && swept % 2 == 0
        && round_void_profile(body);
    // Four curved faces alone could be two circular bores OR four corners
    // of one rounded opening. Only the corresponding shared cert may admit it.
    let rounded_void = !open
        && !round_void
        && swept == 4
        && super::super::step_rounded_void_cert::rounded_void_profile(body);
    let d_void = !open && swept == 3 && super::super::step_d_void_cert::d_void_profile(body);
    // Counts are only a dispatch hint. The same mixed-section certificate
    // used on ingress must prove the capsule perimeter and both hole rings.
    let capsule_mixed =
        !open && !round_void && !rounded_void && swept == 4 && body.faces.len() == 12;
    if capsule_mixed {
        super::super::validate::validate(body, 1e-9)?;
        check(
            super::super::step_d_void_cert::capsule_mixed_profile(body),
            "solid is outside the certified capsule mixed-hole profile",
        )?;
    }
    // In a mixed capsule, only the bore uses reflected principal charts;
    // look up the signed interval per face/edge rather than reflecting all
    // half-turns in the same shell. The outer capsule remains positive.
    let half_turn = round_void || d_void || capsule_mixed;
    let capsule = !open && swept == 2 && body.faces.len() == 6;
    if capsule {
        super::super::validate::validate(body, 1e-9)?;
        check(
            capsule_profile::certify(body).is_some(),
            "solid is outside the certified capsule profile",
        )?;
    }
    let edge_round = !open
        && swept == 1
        && body.faces.len() > 5
        && super::super::fillet::step_fillet_cert::certified_normal_round(body);
    let swept_solid = wedge || edge_round || half_turn || rounded_void || capsule;
    if !((swept == 0 && (!has_arc || (open && body.faces.len() == 1))) || (swept_solid && has_arc))
    {
        return Err(err(format!(
            "finite arcs require a supported planar sheet, normal quarter wedge, up to {MAX_ROUND_VOID_HOLES} certified circular openings, one certified rounded rectangle, or a certified mixed D slab"
        )));
    }
    let closed_ridge = super::super::validate::closed_ridge_exchange_proof(body, 1e-9).transpose()?;
    // No entities are constructed until the supported profile is established.
    let mut w = Writer {
        entities: vec![],
        affine_mm: affine_sheet::emit_mm(body)?,
        integer_portal:cardinal_mm,
    };
    let revolution = if body
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::RevolvedSurface { .. }))
    {
        Some(revolution::prepare(&mut w, body)?)
    } else {
        None
    };

    let mut vs = HashMap::new();
    let mut es = HashMap::new();
    let mut cs = HashMap::new();
    let mut ls = HashMap::new();
    let mut fs = HashMap::new();
    for v in &body.vertices {
        let p = w.triple("CARTESIAN_POINT", v.position)?;
        vs.insert(
            &v.id,
            w.put(format!("VERTEX_POINT({},#{p})", label(&v.id.0)?)),
        );
    }
    let mut pre_surfaces = HashMap::new();
    let mut edge_pcs: HashMap<&EdgeId, Vec<u64>> = HashMap::new();
    if super::super::validate::ruled_strip_target(body) {
        panel_strip::write_seam(&mut w, body, &mut pre_surfaces, &mut edge_pcs)?;
    } else if let Some(receipt) = closed_ridge {
        use super::super::validate::ClosedRidgeExchangeProof;
        let proof = match receipt {
            ClosedRidgeExchangeProof::Unit(proof) => proof,
            ClosedRidgeExchangeProof::ExactThreeHalves(proof) => *proof.geometry(),
        };
        panel_strip::write_closed_seam(&mut w, body, proof, &mut pre_surfaces, &mut edge_pcs)?;
    }
    if let [face] = body.faces.as_slice() {
        if open
            && !face.inner_loops.is_empty()
            && matches!(&face.surface,Surface3D::NurbsSurface{surface:s}
                if (s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,2,3))
        {
            affine_sheet::writer(&mut w, body, face, &mut pre_surfaces, &mut edge_pcs)?;
        }
    }

    let rounded_vertices: HashMap<_, _> = if rounded_void {
        body.vertices.iter().map(|v| (&v.id, v.position)).collect()
    } else {
        HashMap::new()
    };
    let cone_seam = write_apex_cone_charts(&mut w, body, &mut pre_surfaces, &mut edge_pcs)?;
    let mut rounded_cap_lines = BTreeSet::new();
    if (has_arc && revolution.is_none())
        || body
            .coedges
            .iter()
            .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
    {
        let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
        let loops: HashMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
        let coedges: HashMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
        let edges: HashMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
        // Follow face loops once. Resolve each referenced trim through the
        // indexes above and attach its STEP PCURVE to this exact EdgeId.
        for f in &body.faces {
            let swept_face = matches!(f.surface, Surface3D::ExtrudedSurface { .. });
            let reflected_chart = if rounded_void && swept_face && f.domain.u.min < 0. {
                Some(principal_quarter(f.domain.u)?)
            } else if half_turn && swept_face {
                hole_principal(f.domain.u)
            } else {
                None
            };
            for lid in f.outer_loop.iter().chain(&f.inner_loops) {
                let l = loops.get(lid).ok_or_else(|| err("missing face loop"))?;
                let rounded_inner_cap = rounded_void
                    && matches!(f.surface, Surface3D::Plane { .. })
                    && f.inner_loops.contains(lid);
                for id in &l.coedges {
                    let c = coedges
                        .get(id)
                        .ok_or_else(|| err("missing coedge in loop"))?;
                    let e = edges
                        .get(&c.edge)
                        .ok_or_else(|| err("missing edge in coedge"))?;
                    if rounded_inner_cap && matches!(e.curve, Curve3D::Line { .. }) {
                        rounded_cap_lines.insert(&e.id);
                    }
                    if super::super::validate::finite_open_cylinder(body) {
                        let support = if let Some(&x) = pre_surfaces.get(&f.id) {
                            x
                        } else {
                            let x = surface_entity(&mut w, &f.surface, false, false, false)?;
                            pre_surfaces.insert(&f.id, x);
                            x
                        };
                        let pc = finite_cylinder::write(&mut w, ctx, support, c)?;
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if swept_face {
                        let PCurve2D::Line { start, end, domain } = c.pcurve else {
                            return Err(err(
                                "extrusion wedge requires an explicit linear chart trace",
                            ));
                        };
                        check(domain == UNIT, "foreign swept chart parameter domain")?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let (start, end) = if c.orientation == Orientation::Forward {
                            (start, end)
                        } else {
                            (end, start)
                        };
                        // STEP circular extrusion inherits its basis parameter
                        // range [0,2π] (ISO 10303-42, 4.5.26 and 4.5.67).
                        // The two signed native half-walls use the equivalent
                        // reflected chart. Lift the complete local rectangle as
                        // one, rails included. Never wrap individual corners:
                        // U=0 and U=2π designate distinct sides of a chart.
                        let (start, end) = if let Some(principal) = reflected_chart {
                            let lift = |[u, v]: [f64; 2]| -> R<[f64; 2]> {
                                let angle = if u == f.domain.u.min {
                                    principal.min
                                } else if u == f.domain.u.max {
                                    principal.max
                                } else {
                                    return Err(err(
                                        "non-corner U on the bounded circular extrusion",
                                    ));
                                };
                                Ok([angle, v])
                            };
                            (lift(start)?, lift(end)?)
                        } else {
                            (start, end)
                        };
                        let trim = put_chart_line(&mut w, start, end)?;
                        let def =
                            w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{trim}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if matches!(e.curve, Curve3D::Arc { .. }) {
                        let PCurve2D::Arc {
                            center,
                            radius,
                            angles,
                            reversed,
                        } = c.pcurve
                        else {
                            return Err(err(
                                "finite edge is missing its authored circular chart trim",
                            ));
                        };
                        let chart = if edge_round {
                            Some(
                                super::super::fillet::step_fillet_cert::end_chart(
                                    e,
                                    &f.surface,
                                    c.orientation,
                                )
                                .ok_or_else(|| {
                                    err("round planar pcurve has no certified directed lift")
                                })?,
                            )
                        } else {
                            None
                        };
                        let reflected = chart.as_ref().is_some_and(|(_, r)| *r)
                            || (half_turn && hole_principal(e.domain).is_some())
                            || (rounded_void && e.domain.min < 0.);
                        let expected = if let Some((pc, _)) = chart {
                            check(
                                matches!(&pc,PCurve2D::Arc{center:k,radius:r,angles:a,..} if *k==center && *r==radius && *a==angles),
                                "round chart differs from its master arc",
                            )?;
                            pc
                        } else if reflected {
                            reflected_void_cap_trim(
                                center,
                                radius,
                                angles,
                                e,
                                &f.surface,
                                c.orientation,
                                rounded_void,
                            )?
                        } else {
                            use_finite_arc(center, radius, angles, e, &f.surface, c.orientation)?
                        };
                        check(
                            matches!(expected, PCurve2D::Arc { reversed: r, .. } if r == reversed),
                            "finite 2D curve sense not supported",
                        )?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let [x, y] = center;
                        let cp = w.put(format!("CARTESIAN_POINT('',({},{}))", real(x), real(y)));
                        let dv = w.put("DIRECTION('',(1.,0.))");
                        let xy = w.put(format!("AXIS2_PLACEMENT_2D('',#{cp},#{dv})"));
                        let cv = w.put(format!("CIRCLE('',#{xy},{})", real(radius)));
                        let trim = if reflected {
                            // Edge orientation follows the 3D support, hence decreases
                            // the angle on the reflected cap support.
                            finite_arc(angles)?;
                            w.put(format!(
                                "TRIMMED_CURVE('',#{cv},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),.F.,.PARAMETER.)",
                                real(angles.max), real(angles.min)))
                        } else {
                            put_trimmed_arc(&mut w, cv, angles)?
                        };
                        let def =
                            w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{trim}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    } else if let PCurve2D::NurbsCurve {
                        degree,
                        knots,
                        control_points,
                        domain,
                    } = &c.pcurve
                    {
                        check(
                            matches!(f.surface, Surface3D::Plane { .. }),
                            "explicit pcurve requires planar support",
                        )?;
                        let support = if let Some(s) = pre_surfaces.get(&f.id) {
                            *s
                        } else {
                            let s = surface_entity(
                                &mut w,
                                &f.surface,
                                half_turn || capsule,
                                rounded_void,
                                d_void,
                            )?;
                            pre_surfaces.insert(&f.id, s);
                            s
                        };
                        let mut n = crate::NurbsCurve::new(
                            *degree,
                            knots.clone(),
                            control_points
                                .iter()
                                .map(|q| {
                                    crate::ControlPoint::new(
                                        Vec3::new(q.position[0], q.position[1], 0.),
                                        q.weight,
                                    )
                                })
                                .collect(),
                            false,
                        )?;
                        check(
                            n.domain() == (domain.min, domain.max),
                            "partial parameter trim unsupported",
                        )?;
                        if c.orientation == Orientation::Reversed {
                            n = n.reverse();
                        }
                        let cv = write_curve(&mut w, &n, true)?;
                        let def = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{cv}),#{ctx})"));
                        let pc = w.put(format!("PCURVE('',#{support},#{def})"));
                        edge_pcs.entry(&c.edge).or_default().push(pc);
                    }
                }
            }
        }
    }
    for e in &body.edges {
        let line = match e.curve {
            Curve3D::Line { start, end } => {
                let p = w.triple("CARTESIAN_POINT", start)?;
                let delta = end - start;
                let len = delta.length();
                check(len.is_finite() && len > 0., "degenerate edge")?;
                let dir = w.triple("DIRECTION", delta)?;
                let vec = w.put(format!("VECTOR('',#{dir},{})", real(len)));
                let line = w.put(format!("LINE('',#{p},#{vec})"));
                if let Some(charts) = edge_pcs.get(&e.id).filter(|_| swept_solid) {
                    // The bounded 3D generator uses the exact shared EdgeId.
                    // A circular bore has two curved owners and two explicit
                    // charts. A rounded rectangle rail has one curved owner
                    // and a planar neighbor whose chart is determined by its
                    // own face and the physical rail; do not invent a PCURVE.
                    check(
                        if rounded_void || capsule {
                            charts.len() == 1
                        } else if round_void {
                            charts.len() == 2
                        } else if d_void || capsule_mixed {
                            // The topology certificate locks one chart to
                            // each outer swept/planar rail and two to each
                            // shared curved bore rail. Only actual face
                            // uses emitted above contribute to this list.
                            (1..=2).contains(&charts.len())
                        } else {
                            true
                        },
                        "incorrect number of explicit wall charts on opening rail",
                    )?;
                    let q = w.triple("CARTESIAN_POINT", end)?;
                    put_trimmed_line(&mut w, line, p, q)
                } else if rounded_cap_lines.contains(&e.id) {
                    let a = *rounded_vertices
                        .get(&e.start)
                        .ok_or_else(|| err("missing rounded cap start vertex"))?;
                    let b = *rounded_vertices
                        .get(&e.end)
                        .ok_or_else(|| err("missing rounded cap end vertex"))?;
                    if a == start && b == end {
                        line
                    } else {
                        // A tangent arc endpoint can be one ULP away from the
                        // authored straight endpoint. Use explicit Cartesian
                        // trims rather than rebuilding the line from vertices.
                        check(
                            a.distance(start) <= ROUNDED_CAP_ENDPOINT_GAP
                                && b.distance(end) <= ROUNDED_CAP_ENDPOINT_GAP,
                            "rounded cap line endpoints exceed STEP uncertainty",
                        )?;
                        let q = w.triple("CARTESIAN_POINT", end)?;
                        put_trimmed_line(&mut w, line, p, q)
                    }
                } else {
                    line
                }
            }
            Curve3D::Circle { frame, radius } => {
                let ax = w.axis(frame)?;
                w.put(format!("CIRCLE('',#{ax},{})", real(radius)))
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let planned = revolution.as_ref().is_some_and(|r| {
                    !r.full && r.edge_pcs.get(&e.id).is_some_and(|p| p.len() == 1)
                });
                check(
                    radius.is_finite()
                        && radius > 0.
                        && angles == e.domain
                        && (planned
                            || edge_pcs
                                .get(&e.id)
                                .is_some_and(|p| p.len() == if swept_solid { 2 } else { 1 })),
                    "finite circular edge requires a valid radius and one authored cap trim",
                )?;
                let ax = arc_axis(&mut w, frame, half_turn || rounded_void)?;
                let circle = w.put(format!("CIRCLE('',#{ax},{})", real(radius)));
                let step_angles = if rounded_void {
                    principal_quarter(angles)?
                } else if half_turn {
                    hole_principal(angles).unwrap_or(angles)
                } else {
                    angles
                };
                put_trimmed_arc(&mut w, circle, step_angles)?
            }
            Curve3D::NurbsCurve { ref curve } => {
                if let Some(plan) = revolution.as_ref().filter(|p| p.seam == &e.id) {
                    plan.meridian
                } else {
                    write_curve(&mut w, curve, false)?
                }
            }
            _ => return Err(err("unsupported edge curve")),
        };
        let line = if let Some(plan) = &revolution {
            let pcs = plan
                .edge_pcs
                .get(&e.id)
                .ok_or_else(|| err("missing revolution chart"))?;
            let kind = if plan.full && plan.seam == &e.id {
                "SEAM_CURVE"
            } else {
                "SURFACE_CURVE"
            };
            w.put(format!("{kind}('',#{line},({}),.CURVE_3D.)", refs(pcs)))
        } else if let Some(pcs) = edge_pcs.remove(&e.id) {
            check(
                (1..=2).contains(&pcs.len()),
                "unsupported pcurve multiplicity",
            )?;
            let kind = if cone_seam.as_ref() == Some(&e.id) {
                "SEAM_CURVE"
            } else {
                "SURFACE_CURVE"
            };
            w.put(format!("{kind}('',#{line},({}),.CURVE_3D.)", refs(&pcs)))
        } else {
            line
        };
        es.insert(
            &e.id,
            w.put(format!(
                "EDGE_CURVE({},#{},#{},#{line},.T.)",
                label(&e.id.0)?,
                lookup(&vs, &e.start)?,
                lookup(&vs, &e.end)?
            )),
        );
    }
    for c in &body.coedges {
        let name = label(&c.id.0)?;
        let edge = lookup(&es, &c.edge)?;
        let orientation = sense(c.orientation);
        let e = if let Some(pc) = revolution.as_ref().and_then(|p| p.seam_pcs.get(&c.id)) {
            format!("SEAM_EDGE({name},*,*,#{edge},{orientation},#{pc})")
        } else {
            format!("ORIENTED_EDGE({name},*,*,#{edge},{orientation})")
        };
        cs.insert(&c.id, w.put(e));
    }
    for l in &body.loops {
        let ids = l
            .coedges
            .iter()
            .map(|i| lookup(&cs, i))
            .collect::<R<Vec<_>>>()?;
        ls.insert(
            &l.id,
            w.put(format!("EDGE_LOOP({},({}))", label(&l.id.0)?, refs(&ids))),
        );
    }
    for f in &body.faces {
        let (s, face_sense) = if let Some(plan) = revolution.as_ref().filter(|p| p.face == &f.id) {
            // ISO 10303-42: order (angle, meridian), not the native (meridian, angle).
            (plan.support, sense(Orientation::Reversed))
        } else if let Some(id) = pre_surfaces.get(&f.id) {
            (*id, sense(f.orientation))
        } else {
            (
                surface_entity(
                    &mut w,
                    &f.surface,
                    half_turn || capsule,
                    rounded_void,
                    d_void,
                )?,
                sense(f.orientation),
            )
        };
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
                "ADVANCED_FACE({},({}),#{s},{})",
                label(&f.id.0)?,
                refs(&bounds),
                face_sense
            )),
        );
    }
    let solid = if let Some(plan) = &void_plan {
        plan.emit(&mut w, &fs)?
    } else {
        let ids = shell
            .faces
            .iter()
            .map(|f| lookup(&fs, f))
            .collect::<R<Vec<_>>>()?;
        let shell = w.put(format!(
            "{}({},({}))",
            if open { "OPEN_SHELL" } else { "CLOSED_SHELL" },
            label(&shell.id.0)?,
            refs(&ids)
        ));
        if open {
            w.put(format!(
                "SHELL_BASED_SURFACE_MODEL({},(#{shell}))",
                label(&body.id.0)?
            ))
        } else {
            w.put(format!(
                "MANIFOLD_SOLID_BREP({},#{shell})",
                label(&body.id.0)?
            ))
        }
    };
    let fine = revolution.as_ref().is_some_and(|p| !p.full);
    finish_file_domain(body, schema, w, solid, open, fine,cardinal_mm)
}
pub(super) fn finish_file(
    body: &BrepBodyV2,
    schema: StepSchema,
    w: Writer,
    solid: u64,
    open: bool,
    fine: bool,
) -> R<String> {
    finish_file_domain(body,schema,w,solid,open,fine,false)
}
fn finish_file_domain(body:&BrepBodyV2,schema:StepSchema,mut w:Writer,solid:u64,open:bool,fine:bool,cardinal_mm:bool)->R<String>{
    check(!cardinal_mm||(!w.affine_mm&&!open),"invalid whole-mm portal writer mode")?;
    let mu = w.put(if w.affine_mm||cardinal_mm {
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))"
    } else {
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))"
    });
    let rad = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let ster = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let accuracy = if w.affine_mm || fine || cardinal_mm {
        "1.E-9"
    } else {
        "1.E-12"
    };
    let tol = w.put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({accuracy}),#{mu},'distance_accuracy_value','')"
    ));
    let profile=if cardinal_mm{cardinal_portal_mm::MARKER}else{""};
    let context=w.put(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{tol}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mu},#{rad},#{ster}))REPRESENTATION_CONTEXT('{profile}','3D'))"));
    let ax = w.axis(identity()?.frame())?;
    let rep = w.put(format!(
        "{}('',(#{ax},#{solid}),#{context})",
        if open {
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
        } else {
            "ADVANCED_BREP_SHAPE_REPRESENTATION"
        }
    ));
    let rep = if body.placement == identity()? {
        rep
    } else {
        let f = body.placement.frame();
        let o = w.triple("CARTESIAN_POINT", f.origin)?;
        let x = w.triple("DIRECTION", f.x_axis)?;
        let y = w.triple("DIRECTION", f.y_axis)?;
        let z = w.triple("DIRECTION", f.normal)?;
        let t = w.put(format!(
            "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',#{x},#{y},#{o},1.,#{z})"
        ));
        let map = w.put(format!("REPRESENTATION_MAP(#{ax},#{rep})"));
        let inst = w.put(format!("MAPPED_ITEM('',#{map},#{t})"));
        w.put(format!("SHAPE_REPRESENTATION('',(#{inst}),#{context})"))
    };
    let app = w.put("APPLICATION_CONTEXT('mechanical design')");
    let (year, protocol) = match schema {
        StepSchema::Ap214 => (2000, "automotive_design"),
        StepSchema::Ap242 => (2014, "ap242_managed_model_based_3d_engineering"),
    };
    w.put(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','{protocol}',{year},#{app})"
    ));
    let pc = w.put(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let name = label(&body.id.0)?;
    let product = w.put(format!("PRODUCT({name},{name},'',(#{pc}))"));
    let pdf = w.put(format!("PRODUCT_DEFINITION_FORMATION('1','',#{product})"));
    let pdc = w.put(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let pd = w.put(format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = w.put(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    w.put(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    let mut s=format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Exact B-rep geometry'),'2;1');\nFILE_NAME('body.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n",schema.name());
    use std::fmt::Write;
    for (i, v) in w.entities.iter().enumerate() {
        writeln!(s, "#{}={v};", i + 1).map_err(|_| err("cannot format STEP entity"))?;
    }
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(s)
}

