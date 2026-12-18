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
