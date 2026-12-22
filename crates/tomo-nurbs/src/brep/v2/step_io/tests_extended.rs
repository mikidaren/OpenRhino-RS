#[test]
fn writer_refuses_inconsistent_public_spline_grid() {
    let s = crate::NurbsSurface {
        num_u: usize::MAX,
        num_v: 2,
        degree_u: 1,
        degree_v: 1,
        control_points: vec![],
        knots_u: vec![],
        knots_v: vec![],
    };
    let mut w = Writer {
        entities: vec![],
        affine_mm: false,
        integer_portal:false,
    };
    assert!(matches!(
        spline_entity(&mut w, &s),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
    assert!(w.entities.is_empty());
}

/// All invalid examples are small, bounded variations on an accepted file.
#[test]
fn rejects_ill_declared_spline_and_ambiguous_instance_contexts() {
    fn replace_one(input: &str, old: &str, new: &str) -> String {
        assert!(input.contains(old), "fixture does not contain {old}");
        input.replacen(old, new, 1)
    }
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&golden_closed_roof(), ap).unwrap();
        let root = parse(&text).unwrap();
        let child = root.unique("ADVANCED_BREP_SHAPE_REPRESENTATION").unwrap();
        let parent = root.unique("SHAPE_REPRESENTATION").unwrap();
        let placed = root.unique("MAPPED_ITEM").unwrap();
        let map = root.unique("REPRESENTATION_MAP").unwrap();
        let da = root
            .args(child, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)
            .unwrap();
        let axis = da[1].refs().unwrap()[0];
        let ctx = da[2].id().unwrap();
        let raw_ctx = text
            .lines()
            .find(|l| l.starts_with(&format!("#{ctx}=")))
            .unwrap()
            .split_once('=')
            .unwrap()
            .1;
        let with_two_ctx = replace_one(
            &text,
            "ENDSEC;\nEND-ISO",
            &format!("#10000={raw_ctx}\nENDSEC;\nEND-ISO"),
        );
        let shape_id = root.unique("SHAPE_DEFINITION_REPRESENTATION").unwrap();
        let pd = root
            .args(shape_id, "SHAPE_DEFINITION_REPRESENTATION", 2)
            .unwrap()[0]
            .id()
            .unwrap();
        let extra = |entity: &str| {
            replace_one(
                &text,
                "ENDSEC;\nEND-ISO",
                &format!("#10000={entity};\nENDSEC;\nEND-ISO"),
            )
        };
        let spline = "B_SPLINE_SURFACE_WITH_KNOTS('',2,2,";
        let pc = [
            replace_one(&text, spline, "B_SPLINE_SURFACE_WITH_KNOTS('',-1,2,"),
            replace_one(
                &text,
                spline,
                "B_SPLINE_SURFACE_WITH_KNOTS('',999999999999,2,",
            ),
            replace_one(
                &text,
                "(3,3),(3,3),(0.,1.),(0.,1.)",
                "(3,3),(3,0),(0.,1.),(0.,1.)",
            ),
            replace_one(
                &text,
                "(3,3),(3,3),(0.,1.),(0.,1.)",
                "(3,3),(3,999999999999),(0.,1.),(0.,1.)",
            ),
            replace_one(
                &with_two_ctx,
                &format!("SHAPE_REPRESENTATION('',(#{placed}),#{ctx})"),
                &format!("SHAPE_REPRESENTATION('',(#{placed}),#10000)"),
            ),
            replace_one(
                &text,
                &format!("REPRESENTATION_MAP(#{axis},#{child})"),
                &format!("REPRESENTATION_MAP(#{axis},#{parent})"),
            ),
            replace_one(
                &text,
                &format!("MAPPED_ITEM('',#{map},"),
                &format!("MAPPED_ITEM('',#{placed},"),
            ),
            extra(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pd},#{child})")),
            extra("PROPERTY_DEFINITION('orphan','',#9999)"),
            replace_one(
                &text,
                "SI_UNIT($,.METRE.)",
                "SI_UNIT($,.METRE.)SI_UNIT(.MILLI.,.METRE.)",
            ),
        ];
        for input in pc {
            assert!(matches!(
                read_step(&input),
                Err(BrepV2Error::UnsupportedInterchange(_))
            ));
        }
        let simple = write_step(&box_body(), ap).unwrap();
        let data = parse(&simple).unwrap();
        let did = data.unique("SHAPE_DEFINITION_REPRESENTATION").unwrap();
        let link = data
            .args(did, "SHAPE_DEFINITION_REPRESENTATION", 2)
            .unwrap();
        let (d, r) = (link[0].id().unwrap(), link[1].id().unwrap());
        let detached = replace_one(
            &simple,
            &format!("SHAPE_DEFINITION_REPRESENTATION(#{d},#{r})"),
            &format!("SHAPE_DEFINITION_REPRESENTATION(#{d},#{d})"),
        );
        assert!(read_step(&detached).is_err());
    }
}
#[test]
fn planar_rational_trims_project_all_controls_and_keep_direction_and_weights() {
    let plane = Plane::xy();
    let c = crate::NurbsCurve::new(
        2,
        vec![2., 2., 2., 3., 5., 5., 5.],
        vec![
            (0., 0., 1.),
            (0.5, 0.8, 0.75),
            (2.5, 1.7, 0.9),
            (3., 2., 1.),
        ]
        .into_iter()
        .map(|(x, y, w)| crate::ControlPoint::new(Vec3::new(x, y, 0.), w))
        .collect(),
        false,
    )
    .unwrap();
    let edge = |curve| Edge {
        id: EdgeId("trim".into()),
        curve: Curve3D::NurbsCurve { curve },
        domain: ParameterRange { min: 2., max: 5. },
        start: VertexId("a".into()),
        end: VertexId("b".into()),
    };
    let s = Surface3D::Plane { frame: plane };
    for sense in [Orientation::Forward, Orientation::Reversed] {
        let u = trim(&s, &edge(c.clone()), sense, Orientation::Forward).unwrap();
        let (knots, pts) = match u {
            PCurve2D::NurbsCurve {
                knots,
                control_points,
                ..
            } => (knots, control_points),
            _ => panic!("not an exact projected spline"),
        };
        let basis = if sense == Orientation::Forward {
            c.clone()
        } else {
            c.reverse()
        };
        assert_eq!(basis.knots, knots);
        assert_eq!(pts.len(), basis.control_points.len());
        assert!(basis
            .control_points
            .iter()
            .zip(pts)
            .all(|(p, q)| p.weight == q.weight && q.position == [p.pos.x, p.pos.y]));
    }
    let mut off = c;
    off.control_points[1].pos.z = 0.01;
    assert!(trim(&s, &edge(off), Orientation::Forward, Orientation::Forward).is_err());
}
#[test]
fn closed_rational_circular_and_noncircular_patch_twins_remain_exact() {
    use super::super::validate::tests::polar_solid;
    for weight in [std::f64::consts::FRAC_1_SQRT_2, 0.45] {
        let mut b = polar_solid(weight);
        // An unbounded STEP PLANE does not record arbitrary extra UV editing
        // margins. Do not silently shrink them when the caller insists on
        // lossless interchange; author this positive case with its true extent.
        assert!(write_step(&b, StepSchema::Ap242).is_err());
        for (f, (w, h)) in b.faces[1..]
            .iter_mut()
            .zip([(3., 3.), (3., 3.), (7.25, 3.), (7.25, 3.)])
        {
            assert!(matches!(f.surface, Surface3D::Plane { .. }));
            f.domain = SurfaceDomain {
                u: ParameterRange { min: 0., max: w },
                v: ParameterRange { min: 0., max: h },
            };
        }
        // The projected curve and an authored, tolerance-consistent 2D curve
        // are distinct stored data. The actual PCURVE, not reprojection, wins.
        let original = b.clone();
        let c = b
            .coedges
            .iter_mut()
            .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .unwrap();
        let PCurve2D::NurbsCurve {
            ref mut control_points,
            ..
        } = c.pcurve
        else {
            unreachable!()
        };
        control_points[1].position[0] = control_points[1].position[0].next_down();
        assert_ne!(b, original);
        super::super::validate::validate(&b, 1e-9).unwrap();
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&b, ap).unwrap();
            let invalid = step.replacen(
                "PARAMETRIC_REPRESENTATION_CONTEXT()",
                "PARAMETRIC_REPRESENTATION_CONTEXT(3)",
                1,
            );
            assert!(read_step(&invalid).is_err());
            let invalid = step.replace(".CURVE_3D.", ".PCURVE_S2.");
            assert!(read_step(&invalid).is_err());
            let invalid = step.replacen(
                "CARTESIAN_POINT('',(2.9999999999999996,3.))",
                "CARTESIAN_POINT('',(2.9,3.))",
                1,
            );
            assert_ne!(step, invalid);
            assert!(read_step(&invalid).is_err());
            assert_eq!(step.matches("RATIONAL_B_SPLINE_SURFACE(").count(), 1);
            assert_eq!(step.matches("RATIONAL_B_SPLINE_CURVE(").count(), 4); // two 3D, two 2D
            assert_eq!(step.matches("=SURFACE_CURVE(").count(), 2);
            assert_eq!(step.matches("=PCURVE(").count(), 2);
            assert_eq!(step.matches("=CLOSED_SHELL(").count(), 1);
            let reopened = read_step(&step).unwrap();
            assert_eq!(reopened, b);
            let Surface3D::NurbsSurface { surface } = &reopened.faces[0].surface else {
                panic!("expected rational patch")
            };
            let (a, z) = surface.domain_u();
            let (c, d) = surface.domain_v();
            let p = surface.evaluate((a + z) * 0.5, (c + d) * 0.5);
            if weight == std::f64::consts::FRAC_1_SQRT_2 {
                assert!((p.x * p.x + p.z * p.z - 9.).abs() < 1e-12);
            } else {
                assert!((p.x * p.x + p.z * p.z - 9.).abs() > 0.1);
            }
        }
    }
}
fn mm_model_with_two_chart_seam() -> String {
    use super::super::primitives::create_cylinder;
    let body = create_cylinder(
        BodyId("millimetre fixture".into()),
        identity().unwrap(),
        2.,
        10.,
    )
    .unwrap();
    let mut text = write_step(&body, StepSchema::Ap214).unwrap();
    let d = parse(&text).unwrap();
    let cylinder = d.unique("CYLINDRICAL_SURFACE").unwrap();
    let cap = |height| {
        d.0.iter()
            .find(|(_, v)| {
                v.is("PLANE")
                    && d.frame(v.args("PLANE", 2).unwrap()[1].id().unwrap(), 1.)
                        .unwrap()
                        .origin
                        .z
                        == height
            })
            .map(|(&i, _)| i)
            .unwrap()
    };
    let point = |token| -> Vec3 {
        d.triple(
            d.args(token, "VERTEX_POINT", 2).unwrap()[1].id().unwrap(),
            "CARTESIAN_POINT",
        )
        .unwrap()
    };
    let mut w = Writer {
        entities: vec![],
        affine_mm: false,
        integer_portal:false,
    };
    let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','chart'))");
    fn r(i: u64) -> String {
        format!("#{n}", n = 2000 + i)
    }
    let mk_uv = |w: &mut Writer, surface, kind: &str, coordinate: &str, direction: &str| {
        let p = r(w.put(format!("CARTESIAN_POINT('',({coordinate}))")));
        let q = r(w.put(format!("DIRECTION('',({direction}))")));
        let support = if kind == "LINE" {
            let v = r(w.put(format!("VECTOR('',{q},1.)")));
            r(w.put(format!("LINE('',{p},{v})")))
        } else {
            let axes = r(w.put(format!("AXIS2_PLACEMENT_2D('',{p},{q})")));
            r(w.put(format!("CIRCLE('',{axes},2.)")))
        };
        let rep = r(w.put(format!(
            "DEFINITIONAL_REPRESENTATION('',({support}),{})",
            r(ctx)
        )));
        r(w.put(format!("PCURVE('',#{surface},{rep})")))
    };
    for (&i, item) in &d.0 {
        if !item.is("EDGE_CURVE") {
            continue;
        }
        let args = item.args("EDGE_CURVE", 5).unwrap();
        let geom = args[3].id().unwrap();
        let h = point(args[1].id().unwrap()).z;
        let circle = d.get(geom).unwrap().is("CIRCLE");
        let a = if circle {
            mk_uv(
                &mut w,
                cylinder,
                "LINE",
                &format!("0.,{}", real(h)),
                "1.,0.",
            )
        } else {
            mk_uv(&mut w, cylinder, "LINE", "6.28318530718,0.", "0.,1.")
        };
        let b = if circle {
            mk_uv(&mut w, cap(h), "CIRCLE", "0.,0.", "1.,0.")
        } else {
            mk_uv(&mut w, cylinder, "LINE", "0.,0.", "0.,1.")
        };
        let wrapper = r(w.put(format!(
            "{}('',#{geom},({a},{b}),.PCURVE_S1.)",
            if circle {
                "SURFACE_CURVE"
            } else {
                "SEAM_CURVE"
            }
        )));
        let prefix = format!("#{i}=EDGE_CURVE(");
        let line = text
            .lines()
            .find(|l| l.starts_with(&prefix))
            .unwrap()
            .to_owned();
        let replacement = line.replace(&format!(",#{geom},.T.)"), &format!(",{wrapper},.T.)"));
        assert_ne!(replacement, line);
        text = text.replace(&line, &replacement);
    }
    let mut addition = String::new();
    for (i, line) in w.entities.iter().enumerate() {
        addition.push_str(&format!("{}={line};\n", r(i as u64 + 1)));
    }
    text.replace("ENDSEC;\nEND-ISO", &format!("{addition}ENDSEC;\nEND-ISO"))
        .replace("SI_UNIT($,.METRE.)", "SI_UNIT(.MILLI.,.METRE.)")
}
#[test]
fn axis_trim_uses_mixed_metres_and_radians_and_requires_both_seam_sides() {
    let s = mm_model_with_two_chart_seam();
    let body = read_step(&s).unwrap();
    assert_eq!(
        (
            body.vertices.len(),
            body.edges.len(),
            body.coedges.len(),
            body.faces.len()
        ),
        (2, 3, 6, 3)
    );
    let side = body
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap();
    assert_eq!(
        side.domain,
        SurfaceDomain {
            u: ParameterRange { min: 0., max: TURN },
            v: ParameterRange { min: 0., max: 0.01 }
        }
    );
    let m = super::super::measure::volume_centroid(&body, 1e-9).unwrap();
    assert!((m.volume - std::f64::consts::PI * 0.002f64.powi(2) * 0.01).abs() < 1e-20);
    assert!(m.centroid.distance(Vec3::new(0., 0., 0.005)) < 1e-12);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(
            read_step(&write_step(&body, schema).unwrap()).unwrap(),
            body
        );
    }
    for (old, new) in [
        ("(6.28318530718,0.)", "(0.,0.)"), // duplicates one orbit, leaves the other unrepresented
        ("(6.28318530718,0.)", "(7.28318530718,0.)"), // geometric disagreement
        ("(0.,10.)", "(0.,10000.)"),       // chart's axial length must be scaled
        ("SI_UNIT($,.RADIAN.)", "SI_UNIT(.MILLI.,.RADIAN.)"),
        (
            "PARAMETRIC_REPRESENTATION_CONTEXT()",
            "PARAMETRIC_REPRESENTATION_CONTEXT(1)",
        ),
        (".PCURVE_S1.", ".PCURVE_S2."), // cap circle is not an admitted side-line master
    ] {
        let bad = s.replace(old, new);
        assert_ne!(bad, s, "wrong fixture: {old}");
        assert!(
            matches!(read_step(&bad), Err(BrepV2Error::UnsupportedInterchange(_))),
            "must reject: {old}→{new}"
        );
    }
}

#[test]
fn standalone_shape_does_not_flatten_product_occurrences() {
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let mut body = box_body();
        // Entity type recognition must not reject mere matching label text.
        body.id = BodyId("NEXT_ASSEMBLY_USAGE_OCCURRENCE".into());
        let step = write_step(&body, ap).unwrap();
        assert_eq!(read_step(&step).unwrap(), body);
        let d = parse(&step).unwrap();
        let child = d.unique("PRODUCT_DEFINITION").unwrap();
        let app = d.unique("PRODUCT_CONTEXT").unwrap();
        let ctx = d.unique("PRODUCT_DEFINITION_CONTEXT").unwrap();
        let parent = "#2003";
        let parent_rows=format!("#2001=PRODUCT('host','host','',(#{app}));\n#2002=PRODUCT_DEFINITION_FORMATION('','',#2001);\n#2003=PRODUCT_DEFINITION('design','',#2002,#{ctx});\n");
        let cases=[
            ("NEXT_ASSEMBLY_USAGE_OCCURRENCE",format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','component','',{parent},#{child},$)")),
            ("PROMISSORY_USAGE_OCCURRENCE",format!("PROMISSORY_USAGE_OCCURRENCE('planned','pending','',{parent},#{child},$)")),
            ("ASSEMBLY_COMPONENT_USAGE",format!("ASSEMBLY_COMPONENT_USAGE('1','component','',{parent},#{child},$)")),
            ("NEXT_ASSEMBLY_USAGE_OCCURRENCE",format!("(ASSEMBLY_COMPONENT_USAGE($)NEXT_ASSEMBLY_USAGE_OCCURRENCE()PRODUCT_DEFINITION_RELATIONSHIP('1','component','',{parent},#{child})PRODUCT_DEFINITION_USAGE())")),
            ("PRODUCT_DEFINITION_OCCURRENCE",format!("PRODUCT_DEFINITION_OCCURRENCE('1',$,$,#{child},$)")),
        ];
        for (expected, occurrence) in cases {
            let altered = step.replace(
                "ENDSEC;\nEND-ISO",
                &format!("{parent_rows}#2004={occurrence};\nENDSEC;\nEND-ISO"),
            );
            // All refs are sound, and no assembly shape/relationship/placement
            // was added. The explicit occurrence kind alone must refuse.
            parse(&altered).unwrap();
            let err = read_step(&altered).unwrap_err();
            let BrepV2Error::UnsupportedInterchange(reason) = err else {
                panic!("wrong error: {err}")
            };
            let keyword = if occurrence.starts_with('(') {
                "ASSEMBLY_COMPONENT_USAGE"
            } else {
                expected
            };
            assert_eq!(
                reason,
                format!("assembly occurrence entity not supported: {keyword}")
            );
        }
    }
}

fn planar_sector(start: f64, end: f64) -> BrepBodyV2 {
    use super::super::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};
    let center = [0., 0.];
    let radius = 0.625;
    let uv = |phi: f64| [radius * phi.cos(), radius * phi.sin()];
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            ProfileSegment::Line {
                start: center,
                end: uv(start),
            },
            ProfileSegment::Arc {
                center,
                radius,
                start_angle: start,
                sweep_angle: end - start,
            },
            ProfileSegment::Line {
                start: uv(end),
                end: center,
            },
        ],
        holes: vec![],
    };
    create_planar_srf(BodyId("finite sector".into()), &p, 1e-9).unwrap()
}

#[test]
fn planar_finite_arc_roundtrips_directed_chart_and_exact_parameters() {
    for (start, end) in [(0., std::f64::consts::FRAC_PI_2), (0.125, 1.125)] {
        let b = planar_sector(start, end);
        super::super::validate::validate(&b, 1e-9).unwrap();
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&b, ap).unwrap();
            assert_eq!(step.matches("=TRIMMED_CURVE(").count(), 2);
            assert_eq!(step.matches("=PCURVE(").count(), 1);
            assert_eq!(step.matches("=SURFACE_CURVE(").count(), 1);
            assert_eq!(step.matches("=CIRCLE(").count(), 2);
            assert_eq!(read_step(&step).unwrap(), b);
            let test_patches = [
                (".PARAMETER.)", ".CARTESIAN.)"),
                (
                    "GEOMETRIC_REPRESENTATION_CONTEXT(2)",
                    "GEOMETRIC_REPRESENTATION_CONTEXT(3)",
                ),
                (
                    "PARAMETRIC_REPRESENTATION_CONTEXT()",
                    "PARAMETRIC_REPRESENTATION_CONTEXT(7)",
                ),
                (".CURVE_3D.", ".PCURVE_S2."),
            ];
            for (from, to) in test_patches {
                let bad = step.replacen(from, to, 1);
                assert_ne!(bad, step);
                assert!(matches!(
                    read_step(&bad),
                    Err(BrepV2Error::UnsupportedInterchange(_))
                ));
            }
            for other in [-1., 0., 3., 7.] {
                let source = format!("(PARAMETER_VALUE({}))", real(end));
                let bad = step.replacen(&source, &format!("(PARAMETER_VALUE({}))", real(other)), 1);
                assert_ne!(bad, step);
                assert!(matches!(
                    read_step(&bad),
                    Err(BrepV2Error::UnsupportedInterchange(_))
                ));
            }
        }
    }
    // Preserve exact source phases; this finite profile may not silently wrap a
    // source interval into another equivalent-angle branch.
    let wrapped = planar_sector(-0.125, 0.875);
    assert!(matches!(
        write_step(&wrapped, StepSchema::Ap242),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
}

#[test]
fn planar_finite_arc_reversed_face_keeps_same_model_and_opposite_coedge() {
    let mut b = planar_sector(0., std::f64::consts::FRAC_PI_2);
    b.faces[0].orientation = Orientation::Reversed;
    b.loops[0].coedges.reverse();
    for c in &mut b.coedges {
        c.orientation = Orientation::Reversed;
        match &mut c.pcurve {
            PCurve2D::Line { start, end, .. } => std::mem::swap(start, end),
            PCurve2D::Arc { reversed, .. } => *reversed = true,
            _ => unreachable!(),
        };
    }
    super::super::validate::validate(&b, 1e-9).unwrap();
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&b, ap).unwrap();
        assert_eq!(read_step(&step).unwrap(), b);
    }
}

#[test]
fn normal_quarter_wedge_roundtrips_bounded_sweep_charts_and_caps() {
    use super::super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
    let r = 3.;
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            ProfileSegment::Line {
                start: [0., 0.],
                end: [r, 0.],
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: r,
                start_angle: 0.,
                sweep_angle: std::f64::consts::FRAC_PI_2,
            },
            ProfileSegment::Line {
                start: [0., r],
                end: [0., 0.],
            },
        ],
        holes: vec![],
    };
    let b = create_extrude_profile(
        BodyId("Normal quarter".into()),
        &p,
        Vec3::new(0., 0., 4.),
        1e-9,
    )
    .unwrap();
    let v = std::f64::consts::PI * r * r;
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, ap).unwrap();
        assert_eq!(s.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 1);
        assert_eq!(s.matches("=PCURVE(").count(), 6);
        assert_eq!(s.matches("=CLOSED_SHELL(").count(), 1);
        let back = read_step(&s).unwrap();
        assert_eq!(back, b);
        let m = super::super::measure::measure(&back).unwrap();
        assert!((m.volume - v).abs() < 1e-11);
        let extension = s.replacen(
            "PARAMETRIC_REPRESENTATION_CONTEXT()",
            "PARAMETRIC_REPRESENTATION_CONTEXT(3)",
            1,
        );
        assert!(read_step(&extension).is_err());
        let d = parse(&s).unwrap();
        let id = d.unique("SURFACE_OF_LINEAR_EXTRUSION").unwrap();
        let a = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3).unwrap();
        let v = a[2].id().unwrap();
        let line = s
            .lines()
            .find(|l| l.starts_with(&format!("#{v}=VECTOR(")))
            .unwrap();
        let wrong = s.replace(line, &line.replace(",4.)", ",8.)"));
        assert_ne!(wrong, s);
        assert!(read_step(&wrong).is_err());
    }
    for delta in [Vec3::new(0.75, -0.5, 4.), Vec3::new(0., 0., -4.)] {
        let n = create_extrude_profile(BodyId("out of scope".into()), &p, delta, 1e-9).unwrap();
        super::super::validate::validate(&n, 1e-9).unwrap();
        assert!(matches!(
            write_step(&n, StepSchema::Ap242),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

#[path = "../step_mixed_line_seam_tests.rs"]
mod mixed_line_seam_tests;
