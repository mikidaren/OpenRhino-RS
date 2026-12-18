use super::{
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_sweep2,
    tessellate::tessellate,
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, ShellKind, Surface3D,
};
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::Vec3;

fn rail(points: [Vec3; 3], weight: f64, range: [f64; 2]) -> NurbsCurve {
    let [a, b] = range;
    NurbsCurve::new(
        2,
        vec![a, a, a, b, b, b],
        points
            .into_iter()
            .enumerate()
            .map(|(i, p)| ControlPoint::new(p, if i == 1 { weight } else { 1. }))
            .collect(),
        false,
    )
    .unwrap()
}

fn check(b: &BrepBodyV2, l: &NurbsCurve, r: &NurbsCurve) {
    validate(b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (4, 4, 1, 1, 4)
    );
    assert_eq!(b.shells.len(), 1);
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("no exact ruled tensor surface")
    };
    assert_eq!(
        (
            surface.degree_u,
            surface.degree_v,
            surface.num_u,
            surface.num_v
        ),
        (1, 2, 2, 3)
    );
    assert_eq!(
        surface.control_points.iter().collect::<Vec<_>>(),
        l.control_points
            .iter()
            .chain(&r.control_points)
            .collect::<Vec<_>>()
    );
    assert_eq!(surface.knots_v, l.knots);
    assert_eq!(surface.knots_u, [0., 0., 1., 1.]);
    let edges = b
        .edges
        .iter()
        .filter_map(|e| match &e.curve {
            Curve3D::NurbsCurve { curve } => Some(curve),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(edges.len(), 2);
    assert!(edges.contains(&l) && edges.contains(&r));
    let (a, z) = l.domain();
    for t in [0., 0.23, 0.5, 0.68, 1.] {
        let v = a + (z - a) * t;
        for u in [0., 0.33, 0.91, 1.] {
            assert!(
                surface
                    .evaluate(u, v)
                    .distance(l.evaluate(v).lerp(r.evaluate(v), u))
                    < 1e-10
            );
        }
    }
    let render = tessellate(b, 0.025).unwrap();
    assert!(!render.triangle_face_ids.is_empty());
    assert!(render
        .triangle_face_ids
        .iter()
        .all(|id| *id == b.faces[0].id));
    assert!(b
        .edges
        .iter()
        .all(|e| render.edge_segment_ids.contains(&e.id)));
    let j = serde_json::to_string(b).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&j).unwrap()).unwrap(),
        j
    );
}

fn dual_step(b: &BrepBodyV2, w: f64) {
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let x = write_step(b, ap).unwrap();
        assert_eq!(x.matches("RATIONAL_B_SPLINE_SURFACE(").count(), 1);
        assert_eq!(x.matches("RATIONAL_B_SPLINE_CURVE(").count(), 2);
        assert_eq!(x.matches("=OPEN_SHELL(").count(), 1);
        assert!(!x.contains("FACETED_BREP(") && !x.contains("TRIANGULATED_"));
        let read = read_step(&x).unwrap();
        assert_eq!(&read, b);
        assert_eq!(write_step(&read, ap).unwrap(), x);
        let weight_row = format!("RATIONAL_B_SPLINE_CURVE((1.,{w},1.))");
        assert_eq!(x.matches(&weight_row).count(), 2);
        let crooked = x.replacen(
            &weight_row,
            &format!("RATIONAL_B_SPLINE_CURVE((1.,{},1.))", w + 0.125),
            1,
        );
        assert!(matches!(
            read_step(&crooked),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::UnsupportedGeometry { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

#[test]
fn sweep2_curved_canopy_native_dual_step() {
    let p = Vec3::zero();
    let q = Vec3::new(3., 0., 0.);
    let s = Vec3::new(0., 2., 2.);
    let r = Vec3::new(4., 3., 2.);
    assert_eq!((q - p).cross(s - p).dot(r - p), -6.);
    let section = NurbsCurve::line(p, q);
    let make = |a: &NurbsCurve, b: &NurbsCurve| {
        create_sweep2(
            BodyId("two curved rails canopy".into()),
            a,
            b,
            &section,
            1e-8,
        )
    };
    for w in [0.65, 1.5] {
        let l = rail([p, Vec3::new(0.15, 1., 0.8), s], w, [2., 6.]);
        let r = rail([q, Vec3::new(3.3, 1.5, 1.2), r], w, [2., 6.]);
        let b = make(&l, &r).unwrap();
        check(&b, &l, &r);
        assert!(matches!(
            make(&l, &r.reverse()),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
        let mut bad = r.clone();
        bad.control_points[1].weight = w + 0.125;
        assert!(matches!(
            make(&l, &bad),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        dual_step(&b, w);
    }
}

#[test]
fn sweep2_curved_canopy_independent_mm_complete_native_domain() {
    let raw = include_str!("fixtures/sweep2-canopy-214.stp");
    let decl = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(decl).count(), 1);
    let other = raw.replace(
        decl,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    let l = rail(
        [Vec3::zero(), Vec3::new(0.25, 2., 1.), Vec3::new(0., 4., 0.)],
        0.75,
        [2., 6.],
    );
    let r = rail(
        [
            Vec3::new(4., 0., 0.),
            Vec3::new(5., 2.5, 1.5),
            Vec3::new(5., 5., 1.),
        ],
        0.75,
        [2., 6.],
    );
    for input in [raw, &other] {
        let b = read_step(input).unwrap();
        check(&b, &l, &r);
        let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
            panic!("no authored surface")
        };
        assert!(
            surface
                .evaluate(0.5, 4.)
                .distance(Vec3::new(135. / 56., 9. / 4., 19. / 28.))
                < 1e-12
        );
        dual_step(&b, 0.75);
    }
}
