use super::super::super::{migrate, tessellate};
use super::*;
use crate::brep::{BrepFace, BrepSolid};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};

const RAW: &str = include_str!("fixtures/affine_quad_cutout_mm.stp");
fn native() -> BrepBodyV2 {
    let p = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| ControlPoint::new(Vec3::new(4. * i as f64, 3. * j as f64, 0.5), 1.))
        })
        .collect();
    let s = NurbsSurface::new(
        2,
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![-3., -3., -3., 5., 5., 5.],
        3,
        3,
        p,
    )
    .unwrap();
    let loops = vec![
        vec![[2., -3.], [6., -3.], [6., 5.], [2., 5.]],
        vec![[3., -1.], [3., 2.], [5., 3.], [4., -1.]],
    ];
    let mut f = BrepFace::from_uv_loops(s, loops, false).unwrap();
    for (k, e) in f.loops.iter_mut().flat_map(|l| &mut l.edges).enumerate() {
        let mut p = vec![
            ControlPoint::new(e.start(), 0.75),
            ControlPoint::new(e.end(), 0.75),
        ];
        e.reversed = k % 2 == 1;
        if e.reversed {
            p.reverse();
        }
        e.curve = NurbsCurve::new(1, vec![3., 3., 7., 7.], p, false).unwrap();
    }
    let old = BrepSolid {
        name: "native affine sheet".into(),
        faces: vec![f],
        closed: false,
    };
    migrate::migrate_solid(BodyId("native affine".into()), &old)
        .unwrap()
        .body
}

fn observe(b: &BrepBodyV2) {
    assert_eq!(
        (
            b.shells.len(),
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (1, 8, 8, 1, 2, 8)
    );
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        panic!("affine STEP flattened a spline")
    };
    assert_eq!(s.knots_u, [2., 2., 2., 6., 6., 6.]);
    assert_eq!(s.knots_v, [-3., -3., -3., 5., 5., 5.]);
    for (u, v, q) in [
        (2., -3., Vec3::new(0., 0., 0.5)),
        (6., 5., Vec3::new(8., 6., 0.5)),
        (3., 2., Vec3::new(2., 15. / 4., 0.5)),
        (4., 2.5, Vec3::new(4., 33. / 8., 0.5)),
        (4.5, 1., Vec3::new(5., 3., 0.5)),
        (4.75, 2., Vec3::new(11. / 2., 15. / 4., 0.5)),
    ] {
        assert!(s.evaluate(u, v).distance(q) < 1e-12);
    }
    for c in &b.coedges {
        let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            panic!("affine STEP flattened an edge")
        };
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            panic!("missing explicit pcurve")
        };
        assert_eq!(curve.knots, [3., 3., 7., 7.]);
        assert_eq!(e.domain, domain);
        for t in [0., 0.25, 0.5, 0.75, 1.] {
            let u = start[0] * (1. - t) + end[0] * t;
            let v = start[1] * (1. - t) + end[1] * t;
            let t = if c.orientation == Orientation::Forward {
                t
            } else {
                1. - t
            };
            assert!(s.evaluate(u, v).distance(curve.evaluate(3. + 4. * t)) < 1e-12);
        }
    }
    let mesh = tessellate::tessellate(b, 0.005).unwrap();
    let mut area = 0.;
    let mut hole = false;
    let mut outside = false;
    for (j, t) in mesh.mesh.indices.chunks_exact(3).enumerate() {
        let p = |i: usize| Vec3::from_f32(mesh.mesh.positions[t[i] as usize]);
        let (p, q, r) = (p(0), p(1), p(2));
        area += 0.5 * (q - p).cross(r - p).length();
        let inside = |x, y| {
            let x = Vec3::new(x, y, 0.5);
            let a = [
                (q - p).cross(x - p).z,
                (r - q).cross(x - q).z,
                (p - r).cross(x - r).z,
            ];
            a.iter().all(|&x| x >= 0.) || a.iter().all(|&x| x <= 0.)
        };
        hole |= inside(3., 9. / 4.);
        if inside(11. / 2., 9. / 4.) {
            outside = true;
            assert_eq!(mesh.triangle_face_ids[j], f.id);
        }
    }
    assert!(!hole && outside && (area - 40.5).abs() < 1e-12);
}

#[test]
fn affine_step_preserves_inclined_cutout_and_native_edge_domains() {
    let b = native();
    assert!(b
        .coedges
        .iter()
        .any(|c| c.orientation == Orientation::Reversed));
    assert!(b.edges.iter().all(
        |e| matches!(&e.curve, Curve3D::NurbsCurve{curve} if curve.control_points[0].weight==0.75)
    ));
    let mut posed = b.clone();
    posed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -2., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let ap = RAW.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [RAW, ap.as_str()] {
        let authored = read_step(raw).unwrap();
        for target in [&authored, &b, &posed] {
            observe(target);
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let data = write_step(target, schema).unwrap();
                assert!(
                    data.contains("SI_UNIT($,.METRE.)")
                        && !data.contains("SI_UNIT(.MILLI.,.METRE.)")
                );
                assert_eq!(data.matches("PCURVE(").count(), 8);
                assert_eq!(data.matches("FACE_BOUND(").count(), 1);
                assert!(!data.contains("FACETED_BREP"));
                let reopened = read_step(&data).unwrap();
                assert_eq!(&reopened, target);
                assert_eq!(write_step(&reopened, schema).unwrap(), data);
            }
        }
    }
}

#[test]
fn affine_step_rejects_wrong_use_outer_owner_original_domain_and_hidden_warp() {
    let ap = RAW.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [RAW, ap.as_str()] {
        let expected = read_step(raw).unwrap();
        let permuted = raw.replace("(#86,#100),#16", "(#100,#86),#16");
        assert_ne!(raw, permuted);
        assert_eq!(read_step(&permuted).unwrap(), expected);
        let orphan=raw.replace("#61=B_SPLINE_CURVE_WITH_KNOTS",
            "#900=DEFINITIONAL_REPRESENTATION('unused UV',(#61),#1);\n#61=B_SPLINE_CURVE_WITH_KNOTS");
        assert!(
            matches!(read_step(&orphan),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("orphan or surplus"))
        );
        let swapped = raw
            .replace("#86=FACE_OUTER_BOUND", "#86=FACE_BOUND")
            .replace("#100=FACE_BOUND", "#100=FACE_OUTER_BOUND");
        assert!(
            matches!(read_step(&swapped), Err(BrepV2Error::InvalidGeometry {entity:TopologyId::Face(_),reason}) if reason.contains("invalid region"))
        );
        let wrong = raw
            .replace(
                "#90=SURFACE_CURVE('',#64,(#63)",
                "#90=SURFACE_CURVE('',#64,(#67)",
            )
            .replace(
                "#93=SURFACE_CURVE('',#68,(#67)",
                "#93=SURFACE_CURVE('',#68,(#63)",
            );
        assert!(
            matches!(read_step(&wrong), Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("exactly lift"))
        );
        let yaw = raw.replace(
            "#11=CARTESIAN_POINT('',(4000.,3000.,500.))",
            "#11=CARTESIAN_POINT('',(4000.,3000.,500.5))",
        );
        assert!(
            matches!(read_step(&yaw),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("not a certified affine"))
        );
        let collapsed = raw.replace(
            "#61=B_SPLINE_CURVE_WITH_KNOTS('',1,(#46,#47),.UNSPECIFIED.,.F.,.F.,(2,2),(3.,7.)",
            "#61=B_SPLINE_CURVE_WITH_KNOTS('',1,(#46,#47),.UNSPECIFIED.,.F.,.F.,(2,2),(.003,.007)",
        );
        assert!(
            matches!(read_step(&collapsed),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("same complete parameter"))
        );
    }
}

#[test]
fn affine_step_authoritative_mm_grid_bypasses_double_rounding_without_snap() {
    let raw = include_str!("fixtures/affine_quad_8100mm.stp");
    let a242 = raw.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for source in [raw, a242.as_str()] {
        let body = read_step(source).unwrap();
        let key = body.vertices.iter().find(|v| v.id.0 == "r1v2").unwrap();
        assert_eq!(key.position.x.to_bits(), 0x40184ccccccccccd);
        assert_eq!((8.1_f64 * 0.75).to_bits(), 0x40184ccccccccccc);
        let encoded = serde_json::to_string(&body).unwrap();
        assert_eq!(migrate::decode_v2_json(&encoded).unwrap(), body);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&body, schema).unwrap();
            assert!(s.contains("SI_UNIT(.MILLI.,.METRE.)") && s.contains("6075.0000"));
            let b = read_step(&s).unwrap();
            assert_eq!(b, body);
            assert_eq!(write_step(&b, schema).unwrap(), s);
        }
        let z = source.replace(",500.))", ",1001.))");
        assert_ne!(z, source);
        let b = read_step(&z).unwrap();
        assert!(b
            .vertices
            .iter()
            .all(|v| v.position.z.to_bits() == 0x3ff004189374bc6a));
        let export = write_step(&b, StepSchema::Ap242).unwrap();
        assert_eq!(read_step(&export).unwrap(), b);
        for bad in [
            "6074.9999999999996",
            "6075.0000000000004",
            "6075.000000000001",
        ] {
            let mutant = source.replace(
                "#51=CARTESIAN_POINT('',(6075.,",
                &format!("#51=CARTESIAN_POINT('',({bad},"),
            );
            assert_ne!(mutant, source);
            assert!(
                matches!(read_step(&mutant),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("certified affine STEP grid"))
            );
        }
        let lexical = source.replace(
            "#51=CARTESIAN_POINT('',(6075.,",
            "#51=CARTESIAN_POINT('',(6.075E+3,",
        );
        assert_ne!(source, lexical);
        assert_eq!(read_step(&lexical).unwrap(), body);

        let distinct_alias = |coordinate: &str| {
            source.replace("#55=VERTEX_POINT('r1v2',#51);",
            &format!("#900=CARTESIAN_POINT('',({coordinate},4500.,500.));\n#55=VERTEX_POINT('r1v2',#900);"))
        };
        assert_eq!(read_step(&distinct_alias("6075.")).unwrap(), body);
        assert!(matches!(read_step(&distinct_alias("6075.0001")),
            Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("source millimetre affine pcurve does not exactly lift")));

        let old = source
            .lines()
            .find(|line| line.starts_with("#16="))
            .unwrap();
        let new="#16=(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,2,((#7,#8,#9),(#10,#11,#12),(#13,#14,#15)),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,3),(3,3),(2.,6.),(-3.,5.),.PIECEWISE_BEZIER_KNOTS.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(((1.,1.,1.),(1.,1.00000000000000001,1.),(1.,1.,1.)))REPRESENTATION_ITEM('affine source')SURFACE());";
        let altered = source.replace(old, new);
        assert!(matches!(read_step(&altered),
            Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("weights differ before rounding")));

        let axis="#900=CARTESIAN_POINT('',(1.E-323,0.,0.));\n#901=DIRECTION('',(0.,0.,1.));\n#902=DIRECTION('',(1.,0.,0.));\n#903=AXIS2_PLACEMENT_3D('',#900,#901,#902);";
        let altered = source.replace(
            "#104=MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#103),#6);",
            &format!("{axis}\n#104=MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#903,#103),#6);"),
        );
        assert!(
            matches!(read_step(&altered),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("certified affine STEP grid") || s.contains("identity axis origin"))
        );
        let mut shifted = body.clone();
        let id = key.id.clone();
        let v = shifted.vertices.iter_mut().find(|v| v.id == id).unwrap();
        v.position.x = v.position.x.next_up();
        for e in &mut shifted.edges {
            let Curve3D::NurbsCurve { curve } = &mut e.curve else {
                unreachable!()
            };
            if e.start == id {
                curve.control_points[0].pos.x = v.position.x;
            }
            if e.end == id {
                curve.control_points[1].pos.x = v.position.x;
            }
        }
        super::super::super::validate::validate(&shifted, 1e-9).unwrap();
        assert!(matches!(
            write_step(&shifted, StepSchema::Ap214),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

#[test]
fn affine_step_mm_preserves_prior_valid_nondimensional_edge_knots() {
    let old = RAW
        .lines()
        .filter(|line| line.starts_with("#29=") || line.starts_with("#32="))
        .fold(RAW.to_string(), |src, line| {
            src.replace(line, &line.replace("(3.,7.)", "(3.0009765625,7.)"))
        });
    assert_ne!(old, RAW);
    let b = read_step(&old).unwrap();
    assert!(b
        .edges
        .iter()
        .any(|e| e.domain.min == 3.0009765625 && e.domain.max == 7.));
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, schema).unwrap();
        assert!(s.contains("SI_UNIT($,.METRE.)"));
        assert_eq!(read_step(&s).unwrap(), b);
    }
}

#[test]
fn affine_step_multiple_holes_sort_only_the_unordered_bound_set() {
    let raw = include_str!("fixtures/affine_quad_two_cutouts_mm.stp");
    let touch = include_str!("fixtures/affine_quad_touching_cutouts_mm.stp");
    let wrap = |s: &str, ap: StepSchema| s.replace(StepSchema::Ap214.name(), ap.name());
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = wrap(raw, ap);
        let expected = read_step(&raw).unwrap();
        assert_eq!(
            expected.faces[0]
                .inner_loops
                .iter()
                .map(|x| x.0.as_str())
                .collect::<Vec<_>>(),
            ["alpha-R", "zeta-L"]
        );
        assert_eq!(
            expected
                .loops
                .iter()
                .map(|x| x.id.0.as_str())
                .collect::<Vec<_>>(),
            ["outer-rim", "zeta-L", "alpha-R"]
        );
        assert_eq!(
            (
                expected.vertices.len(),
                expected.edges.len(),
                expected.coedges.len()
            ),
            (10, 10, 10)
        );
        let a = super::super::super::measure::spline_area_bounds(&expected, 1e-9, 1e-8).unwrap();
        assert!(a.lower <= 45.1875 && a.upper >= 45.1875);
        for order in [
            "(#100,#111,#122)",
            "(#100,#122,#111)",
            "(#111,#100,#122)",
            "(#111,#122,#100)",
            "(#122,#100,#111)",
            "(#122,#111,#100)",
        ] {
            let permuted = raw.replace("(#100,#111,#122)", order);
            assert_eq!(read_step(&permuted).unwrap(), expected);
        }
        let canonical = write_step(&expected, ap).unwrap();
        assert_eq!(read_step(&canonical).unwrap(), expected);
        assert_eq!(
            write_step(&read_step(&canonical).unwrap(), ap).unwrap(),
            canonical
        );
        let mut native_other_order = expected.clone();
        native_other_order.faces[0].inner_loops.reverse();
        super::super::super::validate::validate(&native_other_order, 1e-9).unwrap();
        assert!(matches!(write_step(&native_other_order,ap),
            Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("canonical persistent-ID order")));
        let duplicate = raw.replace("EDGE_LOOP('zeta-L'", "EDGE_LOOP('alpha-R'");
        assert!(
            matches!(read_step(&duplicate),Err(BrepV2Error::UnsupportedInterchange(s))
            if s.contains("duplicate persistent affine STEP loop id"))
        );
        assert!(
            matches!(read_step(&wrap(touch,ap)),Err(BrepV2Error::InvalidGeometry {
            entity:TopologyId::Face(_), reason}) if reason.contains("invalid region"))
        );
    }
}

#[test]
fn affine_step_preserves_numeric_migration_order_and_bounds_multi_hole_work() {
    let create = |holes: usize| {
        let base = native();
        let Surface3D::NurbsSurface { surface: s } = base.faces[0].surface.clone() else {
            unreachable!()
        };
        let mut loops = vec![vec![[2., -3.], [6., -3.], [6., 5.], [2., 5.]]];
        for i in 0..holes {
            let x = 2.25 + 0.75 * (i % 4) as f64;
            let y = -2.5 + 1.25 * (i / 4) as f64;
            loops.push(vec![
                [x, y],
                [x, y + 0.25],
                [x + 0.25, y + 0.25],
                [x + 0.25, y],
            ]);
        }
        let f = BrepFace::from_uv_loops(s, loops, false).unwrap();
        migrate::migrate_solid(
            BodyId(format!("numeric-{holes}")),
            &BrepSolid {
                name: "array of true cutouts".into(),
                faces: vec![f],
                closed: false,
            },
        )
        .unwrap()
        .body
    };
    for holes in [10, 16] {
        let b = create(holes);
        assert_eq!(
            b.faces[0]
                .inner_loops
                .iter()
                .map(|x| x.0.clone())
                .collect::<Vec<_>>(),
            (1..=holes).map(|x| x.to_string()).collect::<Vec<_>>()
        );
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap();
            assert_eq!(read_step(&s).unwrap(), b);
        }
    }
    let b = create(17);
    assert!(matches!(write_step(&b,StepSchema::Ap242),
        Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("count exceeds")));
    let mut ids =
        ["2", "10", "1A", "01", "0", "42949672960000000000000000000"].map(|s| LoopId(s.into()));
    ids.sort_by(loop_order);
    assert_eq!(
        ids.map(|id| id.0),
        ["0", "2", "10", "42949672960000000000000000000", "01", "1A"]
    );
}
