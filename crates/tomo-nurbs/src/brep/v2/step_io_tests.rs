use super::*;

fn box_body() -> BrepBodyV2 {
    let p = |x, y, z| Vec3::new(x, y, z);
    let pos = [
        p(0., 0., 0.),
        p(2., 0., 0.),
        p(2., 3., 0.),
        p(0., 3., 0.),
        p(0., 0., 4.),
        p(2., 0., 4.),
        p(2., 3., 4.),
        p(0., 3., 4.),
    ];
    let mut b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId("West's; solid #5".into()),
        placement: identity().unwrap(),
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    for (i, v) in pos.iter().enumerate() {
        b.vertices.push(Vertex {
            id: VertexId(format!("v{i}")),
            position: *v,
        })
    }
    let mut seen = HashMap::new();
    let mut previous = HashMap::new();
    for (fi, corners) in [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ]
    .iter()
    .enumerate()
    {
        let o = pos[corners[0]];
        let dx = pos[corners[1]] - o;
        let dy = pos[corners[3]] - o;
        let x = dx.normalize();
        let y = dy.normalize();
        let frame = Plane {
            origin: o,
            x_axis: x,
            y_axis: y,
            normal: x.cross(y),
        };
        let lid = LoopId(format!("l{fi}"));
        let mut cs = vec![];
        for j in 0..4 {
            let (a, z) = (corners[j], corners[(j + 1) % 4]);
            let pair = (a.min(z), a.max(z));
            let ei = *seen.entry(pair).or_insert_with(|| {
                let i = b.edges.len();
                b.edges.push(Edge {
                    id: EdgeId(format!("e{i}")),
                    start: b.vertices[pair.0].id.clone(),
                    end: b.vertices[pair.1].id.clone(),
                    curve: Curve3D::Line {
                        start: pos[pair.0],
                        end: pos[pair.1],
                    },
                    domain: UNIT,
                });
                i
            });
            let ci = b.coedges.len();
            let id = CoedgeId(format!("c{ci}"));
            cs.push(id.clone());
            let twin = previous.insert(ei, ci).map(|idx: usize| {
                let c = &mut b.coedges[idx];
                c.twin = Some(id.clone());
                c.id.clone()
            });
            b.coedges.push(Coedge {
                id,
                edge: b.edges[ei].id.clone(),
                twin,
                orientation: if a == pair.0 {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve: PCurve2D::Line {
                    start: projected(frame, pos[a]).unwrap(),
                    end: projected(frame, pos[z]).unwrap(),
                    domain: UNIT,
                },
            })
        }
        b.loops.push(Loop {
            id: lid.clone(),
            coedges: cs,
        });
        b.faces.push(Face {
            id: FaceId(format!("f{fi}")),
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain {
                u: ParameterRange {
                    min: 0.,
                    max: dx.length(),
                },
                v: ParameterRange {
                    min: 0.,
                    max: dy.length(),
                },
            },
            orientation: Orientation::Forward,
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    b.shells.push(Shell {
        id: ShellId("outer".into()),
        kind: ShellKind::Outer,
        faces: b.faces.iter().map(|f| f.id.clone()).collect(),
    });
    b
}
fn analytic_volume(body: &BrepBodyV2) -> f64 {
    body.faces
        .iter()
        .map(|f| {
            let Surface3D::Plane { frame } = f.surface else {
                panic!("expected plane")
            };
            let area = (f.domain.u.max - f.domain.u.min) * (f.domain.v.max - f.domain.v.min);
            frame.origin.dot(frame.normal) * area / 3.
        })
        .sum()
}

#[test]
fn ap214_ap242_box_exact_ids_trims_twins_and_volume() {
    let b = box_body();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, schema).unwrap();
        assert!(s.contains(schema.name()));
        assert_eq!(s.matches("=PLANE(").count(), 6);
        assert_eq!(s.matches("=EDGE_CURVE(").count(), 12);
        assert_eq!(s.matches("=ADVANCED_FACE(").count(), 6);
        assert!(!s.contains("FACETED_BREP"));
        let got = read_step(&s).unwrap();
        assert_eq!(b, got);
        assert_eq!(analytic_volume(&got), 24.);
    }
}
#[test]
fn foreign_labels_units_and_part21_whitespace() {
    let src = write_step(&box_body(), StepSchema::Ap242)
        .unwrap()
        .replace("SI_UNIT($,.METRE.)", "SI_UNIT(.MILLI.,.METRE.)")
        .replace("EDGE_CURVE('e0',", "EDGE_CURVE('',")
        .replace(
            "ADVANCED_FACE(",
            "/* external producer */\n ADVANCED_FACE (",
        );
    let b = read_step(&src).unwrap();
    assert!(b.edges[0].id.0.starts_with('#'));
    assert!((analytic_volume(&b) - 24e-9).abs() < 1e-22);
}
#[test]
fn malformed_or_lossy_inputs_fail_closed() {
    let b = box_body();
    let s = write_step(&b, StepSchema::Ap214).unwrap();
    for bad in [
        s.replace(
            "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'))",
            "FILE_SCHEMA(('OTHER'))",
        ),
        s.replace("=PLANE(", "=CYLINDRICAL_SURFACE("),
        s.replace("SI_UNIT($,.METRE.)", "SI_UNIT($,.RADIAN.)"),
        s.replace("=EDGE_CURVE(", "=POLYLINE("),
        s.replace("#1=CARTESIAN_POINT", "#2=CARTESIAN_POINT"),
        s.replace("END-ISO-10303-21;", ""),
    ] {
        assert!(matches!(
            read_step(&bad),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
    let mut changed = b.clone();
    changed.coedges[0].twin = None;
    assert!(write_step(&changed, StepSchema::Ap242).is_err());
    let mut changed = b;
    changed.faces[0].domain.u.max += 1.;
    assert!(write_step(&changed, StepSchema::Ap214).is_err());
}

#[test]
fn flipped_closed_shell_is_not_a_solid_on_ingress() {
    let mut b = box_body();
    for face in &mut b.faces {
        face.orientation = Orientation::Reversed;
    }
    for l in &mut b.loops {
        l.coedges.reverse();
    }
    for c in &mut b.coedges {
        c.orientation = if c.orientation == Orientation::Forward {
            Orientation::Reversed
        } else {
            Orientation::Forward
        };
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            panic!("not a line")
        };
        std::mem::swap(start, end);
    }
    // The malformed file still has every pair of twins and all closed rings.
    let input = encode_step(&b, StepSchema::Ap242).unwrap();
    assert!(read_step(&input).is_err());
    assert!(write_step(&b, StepSchema::Ap242).is_err());
}

#[test]
fn two_disconnected_boxes_mislabeled_as_one_shell_are_refused() {
    let mut b = box_body();
    let mut second = b.clone();
    let shift = Vec3::new(9., 0., 0.);
    for v in &mut second.vertices {
        v.id.0.push('b');
        v.position = v.position + shift;
    }
    for e in &mut second.edges {
        e.id.0.push('b');
        e.start.0.push('b');
        e.end.0.push('b');
        let Curve3D::Line { start, end } = &mut e.curve else {
            panic!("not a line")
        };
        *start = *start + shift;
        *end = *end + shift;
    }
    for c in &mut second.coedges {
        c.id.0.push('b');
        c.edge.0.push('b');
        c.twin.as_mut().unwrap().0.push('b');
    }
    for l in &mut second.loops {
        l.id.0.push('b');
        for c in &mut l.coedges {
            c.0.push('b')
        }
    }
    for f in &mut second.faces {
        f.id.0.push('b');
        f.outer_loop.as_mut().unwrap().0.push('b');
        let Surface3D::Plane { frame } = &mut f.surface else {
            panic!("not a plane")
        };
        frame.origin = frame.origin + shift;
    }
    b.shells[0]
        .faces
        .extend(second.faces.iter().map(|f| f.id.clone()));
    b.vertices.extend(second.vertices);
    b.edges.extend(second.edges);
    b.coedges.extend(second.coedges);
    b.loops.extend(second.loops);
    b.faces.extend(second.faces);
    let input = encode_step(&b, StepSchema::Ap214).unwrap();
    assert!(input.matches("=CLOSED_SHELL(").count() == 1);
    assert_eq!(input.matches("=ADVANCED_FACE(").count(), 12);
    assert!(read_step(&input).is_err());
}

#[test]
fn analytic_primitive_topology_is_not_faceted_or_rebuilt_from_name() {
    use super::super::primitives::*;
    let (id, placement) = (BodyId("arbitrary #sample".into()), identity().unwrap());
    let inputs = [
        (
            create_box(id.clone(), placement, 2., 3., 4.).unwrap(),
            "PLANE",
        ),
        (
            create_cylinder(id.clone(), placement, 2., 3.).unwrap(),
            "CYLINDRICAL_SURFACE",
        ),
        (
            create_sphere(id.clone(), placement, 2.).unwrap(),
            "SPHERICAL_SURFACE",
        ),
        (
            create_cone(id.clone(), placement, 2., 3.).unwrap(),
            "CONICAL_SURFACE",
        ),
        (
            create_torus(id, placement, 4., 1.).unwrap(),
            "TOROIDAL_SURFACE",
        ),
    ];
    for (b, kind) in inputs {
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap_or_else(|e| panic!("{kind}: {e}"));
            assert!(s.contains(&format!("={kind}(")));
            assert!(!s.contains("FACETED_BREP"));
            assert_eq!(read_step(&s).unwrap(), b);
            if kind != "PLANE" {
                let bad = s.replacen("=CIRCLE(", "=ELLIPSE(", 1);
                assert!(read_step(&bad).is_err());
            }
        }
    }
}

#[test]
fn sole_generic_bound_and_identity_product_wrapper_are_unambiguous() {
    let input = write_step(&box_body(), StepSchema::Ap214)
        .unwrap()
        .replace("FACE_OUTER_BOUND(", "FACE_BOUND(");
    let data = parse(&input).unwrap();
    let rep = data.unique("ADVANCED_BREP_SHAPE_REPRESENTATION").unwrap();
    let a = data
        .args(rep, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)
        .unwrap();
    let placement = a[1].refs().unwrap()[0];
    let ctx = a[2].id().unwrap();
    let shape = data.unique("SHAPE_DEFINITION_REPRESENTATION").unwrap();
    let def = data
        .args(shape, "SHAPE_DEFINITION_REPRESENTATION", 2)
        .unwrap()[0]
        .id()
        .unwrap();
    let input = input.replace(
        &format!("SHAPE_DEFINITION_REPRESENTATION(#{def},#{rep})"),
        &format!("SHAPE_DEFINITION_REPRESENTATION(#{def},#10000)"),
    );
    let input=input.replace("ENDSEC;\nEND-ISO",&format!("#10000=SHAPE_REPRESENTATION('part',(#{placement}),#{ctx});\n#10001=SHAPE_REPRESENTATION_RELATIONSHIP('','',#10000,#{rep});\nENDSEC;\nEND-ISO"));
    assert_eq!(read_step(&input).unwrap(), box_body());
    for bad in [
        input.replace(
            "SHAPE_REPRESENTATION_RELATIONSHIP(",
            "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(",
        ),
        input.replace(&format!("#10000,#{rep}"), &format!("#{rep},#10000")),
        input.replace(
            "SHAPE_REPRESENTATION('part',(",
            "SHAPE_REPRESENTATION('part',(#10000,",
        ),
        input.replace(
            &format!("#10000=SHAPE_REPRESENTATION('part',(#{placement}),#{ctx})"),
            &format!("#10000=SHAPE_REPRESENTATION('part',(#{placement}),#10001)"),
        ),
    ] {
        assert!(read_step(&bad).is_err());
    }
    let b_id = data.0.iter().find(|(_, v)| v.is("FACE_BOUND")).unwrap().0;
    let bad = input.replace(&format!("(#{b_id}),"), &format!("(#{b_id},#{b_id}),"));
    assert!(read_step(&bad).is_err());
}
#[test]
fn curve_parameters_come_from_step_geometry_and_units() {
    let b = super::super::primitives::create_cylinder(
        BodyId("don't infer from name".into()),
        identity().unwrap(),
        2.5,
        6.0,
    )
    .unwrap();
    let text = write_step(&b, StepSchema::Ap242).unwrap();
    let mm = text.replace("SI_UNIT($,.METRE.)", "SI_UNIT(.MILLI.,.METRE.)");
    let rebuilt = read_step(&mm).unwrap();
    let Surface3D::Cylinder { radius, .. } = rebuilt
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap()
        .surface
    else {
        panic!()
    };
    let face = &rebuilt.faces[0];
    let volume = std::f64::consts::PI * radius * radius * (face.domain.v.max - face.domain.v.min);
    assert!((volume - std::f64::consts::PI * 0.0025_f64.powi(2) * 0.006).abs() < 1e-20);
    for bad in [
        text.replace("SI_UNIT($,.RADIAN.)", "SI_UNIT(.MILLI.,.RADIAN.)"),
        text.replace("=CIRCLE(", "=ELLIPSE("),
        text.replace("CYLINDRICAL_SURFACE('',", "SPHERICAL_SURFACE('',"),
    ] {
        assert!(read_step(&bad).is_err());
    }
}
#[test]
fn seam_vertex_defines_full_circle_phase_not_step_circle_reference_axis() {
    let b = super::super::primitives::create_cylinder(
        BodyId("phase test".into()),
        identity().unwrap(),
        2.5,
        6.,
    )
    .unwrap();
    let source = write_step(&b, StepSchema::Ap214).unwrap();
    // Keep both CIRCLE and CYLINDRICAL_SURFACE frames and their X axes; move
    // the topological seam and its two vertices to the opposite generatrix.
    let external = source
        .replace(
            "CARTESIAN_POINT('',(2.5,0.,",
            "CARTESIAN_POINT('',(-2.5,0.,",
        )
        .replace("Exact B-rep geometry", "Exact B-rep geo\nmetry");
    assert_ne!(source, external);
    let parsed = read_step(&external).unwrap();
    let f = &parsed.faces[0];
    assert_eq!(f.domain.u.min, std::f64::consts::PI);
    assert_eq!(f.domain.u.max, std::f64::consts::PI + TURN);
    for e in &parsed.edges {
        if matches!(e.curve, Curve3D::Circle { .. }) {
            assert_eq!(e.domain, f.domain.u);
        }
    }
    assert_eq!(
        read_step(&write_step(&parsed, StepSchema::Ap242).unwrap()).unwrap(),
        parsed
    );
}
#[test]
fn placed_part_and_multilingual_ids_are_lossless_without_moving_local_geometry() {
    let mut b = box_body();
    b.id = BodyId("北京\\塔'柱🔺".into());
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(6e5, 7e5, -7.25),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, ap).unwrap();
        assert!(s.is_ascii());
        assert!(s.contains(r"\X2\5317\X0\"));
        assert!(s.contains(r"\X4\0001F53A\X0\"));
        assert!(s.contains("REPRESENTATION_MAP("));
        assert!(s.contains("MAPPED_ITEM("));
        let back = read_step(&s).unwrap();
        assert_eq!(back, b);
        assert_eq!(
            back.placement.world_point(Vec3::new(2., 3., 4.)).unwrap(),
            Vec3::new(600004., 700002., -4.25)
        );
        for bad in [
            s.replace(r"\X2\5317\X0\", r"\X2\D800\X0\"),
            s.replace(r"\X4\0001F53A\X0\", r"\X4\FFFFFFFF\X0\"),
            s.replace(",1.,#", ",2.,#"),
            s.replace(
                "CARTESIAN_TRANSFORMATION_OPERATOR_3D(",
                "CARTESIAN_TRANSFORMATION_OPERATOR_3DNON_UNIFORM(",
            ),
        ] {
            assert!(read_step(&bad).is_err());
        }
    }
}

#[test]
fn open_rational_quarter_barrel_is_not_a_solid_or_a_faceted_shell() {
    use super::super::sweep_extrude::create_loft;
    use crate::{ControlPoint, NurbsCurve};
    let mid_w = std::f64::consts::FRAC_1_SQRT_2;
    let section = |y| {
        NurbsCurve::new(
            2,
            vec![2., 2., 2., 5., 5., 5.],
            vec![
                ControlPoint::new(Vec3::new(0., y, 3.), 1.),
                ControlPoint::new(Vec3::new(3., y, 3.), mid_w),
                ControlPoint::new(Vec3::new(3., y, 0.), 1.),
            ],
            false,
        )
        .unwrap()
    };
    let b = create_loft(BodyId("穹顶".into()), &[section(0.), section(7.25)], 1e-9).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, ap).unwrap();
        assert_eq!(s.matches("=OPEN_SHELL(").count(), 1);
        assert_eq!(s.matches("=SHELL_BASED_SURFACE_MODEL(").count(), 1);
        assert_eq!(s.matches("RATIONAL_B_SPLINE_SURFACE(").count(), 1);
        assert_eq!(s.matches("RATIONAL_B_SPLINE_CURVE(").count(), 2);
        assert!(!s.contains("MANIFOLD_SOLID_BREP") && !s.contains("FACETED_BREP"));
        let got = read_step(&s).unwrap();
        assert_eq!(got, b);
        let Surface3D::NurbsSurface { surface } = &got.faces[0].surface else {
            panic!("NURBS surface lost")
        };
        let mid = surface.evaluate(3.5, 0.5);
        assert!(
            (mid.x - 3. * mid_w).abs() < 1e-14
                && (mid.z - 3. * mid_w).abs() < 1e-14
                && (mid.y - 3.625).abs() < 1e-14
        );
        // Mutate only one curve's weight: identical endpoints, changed interior.
        assert!(read_step(&s.replacen(&real(mid_w), "0.650", 1)).is_err());
        assert!(read_step(&s.replace("=OPEN_SHELL(", "=CLOSED_SHELL(")).is_err());
    }
}
#[test]
fn polynomial_spline_edges_are_interoperable_with_existing_curve_reader() {
    use super::super::sweep_extrude::create_loft;
    use crate::NurbsCurve;
    let low = NurbsCurve::from_points(
        &[
            Vec3::zero(),
            Vec3::new(1., 2., 0.),
            Vec3::new(2., -1., 0.),
            Vec3::new(3., 0., 0.),
        ],
        3,
        false,
    )
    .unwrap();
    let b = create_loft(
        BodyId("contemporary polynomial roof".into()),
        &[low.clone(), low.translate(Vec3::new(0., 0., 2.))],
        1e-9,
    )
    .unwrap();
    let s = write_step(&b, StepSchema::Ap214).unwrap();
    assert_eq!(read_step(&s).unwrap(), b);
    assert!(s.contains("=B_SPLINE_SURFACE_WITH_KNOTS("));
    let legacy = crate::step_nurbs::parse_step_nurbs_string(&s).unwrap();
    assert!(
        legacy.curves.iter().any(|curve| curve == &low),
        "independent public NURBS simple curve parser"
    );
}
fn golden_closed_roof() -> BrepBodyV2 {
    let unit = vec![0., 0., 0., 1., 1., 1.];
    let net = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                crate::ControlPoint::unweighted(Vec3::new(
                    1.5 * i as f64,
                    j as f64,
                    if (i, j) == (1, 1) { 2. } else { 1. },
                ))
            })
        })
        .collect();
    let roof = crate::NurbsSurface::new(2, 2, unit.clone(), unit, 3, 3, net).unwrap();
    let frame = Plane {
        origin: Vec3::new(6., 8., 10.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    super::super::sweep_extrude::create_heightfield_solid(
        BodyId("闭合屋顶".into()),
        frame,
        3.,
        2.,
        &roof,
        1e-9,
    )
    .unwrap()
}
#[test]
fn closed_heightfield_step_keeps_bspline_roof_eaves_volume_and_world_centroid() {
    let b = golden_closed_roof();
    let centroid = Vec3::new(6.558, 9.5, 11.);
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&b, ap).unwrap();
        assert_eq!(text.matches("=CLOSED_SHELL(").count(), 1);
        assert!(text.contains("=MANIFOLD_SOLID_BREP("));
        assert_eq!(text.matches("=PLANE(").count(), 5);
        assert_eq!(text.matches("=B_SPLINE_SURFACE_WITH_KNOTS(").count(), 1);
        let back = read_step(&text).unwrap();
        assert_eq!(back, b);
        let mass = super::super::measure::volume_centroid(&back, 1e-9).unwrap();
        assert!((mass.volume - 20. / 3.).abs() < 1e-11);
        assert!(mass.centroid.distance(centroid) < 1e-10);
        assert_eq!(back.edges.len(), 12);
        assert_eq!(back.faces.len(), 6);
    }
}
#[test]
fn sloping_multispan_roof_preserves_distinct_interior_knots() {
    let u = vec![0., 0., 0., 0.25, 1., 1., 1.];
    let v = vec![0., 0., 0., 0.75, 1., 1., 1.];
    let mut net = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            let (x, y) = ((u[i + 1] + u[i + 2]) / 2., (v[j + 1] + v[j + 2]) / 2.);
            let z = if (1..=2).contains(&i) && (1..=2).contains(&j) {
                0.75
            } else {
                2. + x + 2. * y + x * y
            };
            net.push(crate::ControlPoint::unweighted(Vec3::new(
                8. * x,
                4. * y,
                z,
            )));
        }
    }
    let roof = crate::NurbsSurface::new(2, 2, u, v, 4, 4, net).unwrap();
    let b = super::super::sweep_extrude::create_heightfield_solid(
        BodyId("不等结点谷顶".into()),
        Plane::xy(),
        8.,
        4.,
        &roof,
        1e-8,
    )
    .unwrap();
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&b, ap).unwrap();
        let back = read_step(&text).unwrap();
        assert_eq!(back, b);
        let m = super::super::measure::volume_centroid(&back, 1e-9).unwrap();
        // Independent per-knot-span exact rational Newton–Cotes integral.
        assert!((m.volume - 682. / 9.).abs() < 1e-10);
        assert!(
            m.centroid
                .distance(Vec3::new(3163. / 682., 2933. / 1364., 3145257. / 2182400.))
                < 1e-10
        );
    }
}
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

#[path = "step_mixed_line_seam_tests.rs"]
mod mixed_line_seam_tests;
