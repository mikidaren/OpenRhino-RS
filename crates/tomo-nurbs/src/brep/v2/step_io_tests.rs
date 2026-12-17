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
        .replace("Analytic solid B-rep", "Analytic solid B-\nrep");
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
