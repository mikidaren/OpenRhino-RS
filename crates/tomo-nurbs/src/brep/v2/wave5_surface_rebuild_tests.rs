use super::super::{tessellate::tessellate, validate::validate};
use super::*;

fn close(a: Vec3, b: Vec3, tolerance: f64) {
    assert!((a - b).length() < tolerance, "{a:?} != {b:?}");
}

fn rational_sheet(source: &str) -> BrepBodyV2 {
    let controls = (0..5)
        .flat_map(|u| {
            (0..4).map(move |v| {
                ControlPoint::new(
                    Vec3::new(u as f64, v as f64, ((u + 1) * v) as f64 * 0.2),
                    1.0 + ((u * 3 + v) % 5) as f64 * 0.17,
                )
            })
        })
        .collect();
    let surface = NurbsSurface::new(
        2,
        3,
        vec![2., 2., 2., 2.3, 3.7, 4., 4., 4.],
        vec![-2., -2., -2., -2., 1., 1., 1., 1.],
        5,
        4,
        controls,
    )
    .unwrap();
    let mut body = build_exact_nurbs_sheet_body(BodyId(source.into()), surface, true).unwrap();
    body.placement = RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(4., -2., 7.),
        Vec3::new(1., 2., 3.),
    ))
    .unwrap();
    body
}

fn patch(body: &BrepBodyV2) -> &NurbsSurface {
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
        panic!("not NURBS")
    };
    surface
}

#[test]
fn wave5_rebuild_interpolates_native_patch_at_requested_greville_nodes() {
    let body = rational_sheet("rebuild");
    let rebuilt = rebuild_surface(&body, 7, 5, 3, 2).unwrap();
    assert_eq!(rebuilt.id, body.id);
    assert_eq!(rebuilt.placement, body.placement);
    assert_eq!(rebuilt.faces[0].id, body.faces[0].id);
    assert_eq!(rebuilt.faces[0].orientation, Orientation::Reversed);
    let (old, new) = (patch(&body), patch(&rebuilt));
    assert_eq!(
        (new.num_u, new.num_v, new.degree_u, new.degree_v),
        (7, 5, 3, 2)
    );
    for u in greville(&new.knots_u, 3, 7) {
        for v in greville(&new.knots_v, 2, 5) {
            close(new.evaluate(u, v), old.evaluate(u, v), 1e-10);
        }
    }
    validate(&rebuilt, 1e-8).unwrap();
    let display = tessellate(&rebuilt, 0.02).unwrap();
    assert!(!display.mesh.edges.is_empty());
    assert!(!display.edge_segment_ids.is_empty());
}

#[test]
fn wave5_change_degree_preserves_rational_multispan_shape_derivatives_and_topology() {
    let before = rational_sheet("elevate");
    let after = change_surface_degree(&before, 5, 4).unwrap();
    let (a, b) = (patch(&before), patch(&after));
    assert_eq!((b.degree_u, b.degree_v), (5, 4));
    assert_eq!(b.knots_u.iter().filter(|k| **k == 2.3).count(), 4);
    assert_eq!(b.knots_u.iter().filter(|k| **k == 3.7).count(), 4);
    assert_eq!(before.placement, after.placement);
    assert_eq!(before.edges, after.edges);
    assert_eq!(before.coedges, after.coedges);
    assert_eq!(before.vertices, after.vertices);
    for i in 0..29 {
        for j in 0..13 {
            let u = 2.0 + 2.0 * (i as f64 / 28.0);
            let v = -2.0 + 3.0 * (j as f64 / 12.0);
            close(a.evaluate(u, v), b.evaluate(u, v), 1e-10);
            let (_, au, av) = a.derivatives(u, v);
            let (_, bu, bv) = b.derivatives(u, v);
            close(au, bu, 3e-9);
            close(av, bv, 3e-9);
        }
    }
    validate(&after, 1e-8).unwrap();
}

#[test]
fn wave5_degree_elevation_keeps_a_nonclamped_closed_curve_geometry() {
    let points = [
        Vec3::new(4., 0., 0.),
        Vec3::new(2., 3., 1.),
        Vec3::new(-1., 3., 0.),
        Vec3::new(-3., 0., 1.),
        Vec3::new(-1., -3., 0.),
        Vec3::new(2., -3., 1.),
    ];
    let source = NurbsCurve::from_control_points(&points, 3, true).unwrap();
    let elevated = elevate_curve(&source, 6).unwrap();
    assert!(elevated.closed);
    assert_eq!(elevated.degree, 6);
    assert_eq!(source.domain(), elevated.domain());
    let (a, b) = source.domain();
    for i in 0..=101 {
        let u = a + (b - a) * (i as f64 / 101.);
        close(source.evaluate(u), elevated.evaluate(u), 1e-10);
        close(source.derivative(u), elevated.derivative(u), 1e-8);
    }
}

#[test]
fn wave5_heightfield_keeps_asymmetric_row_major_samples_in_a_tilted_chart() {
    let plane = Plane::from_origin_normal(Vec3::new(100., -9., 42.), Vec3::new(3., 2., 1.));
    let samples = [0., 0.1, 0.3, 0.5, 0.7, -0.2, 0.4, 0.6, 0.1, 0.2, 0.9, 0.];
    let body = heightfield(BodyId("relief".into()), plane, 8., 3., 3, 4, 2., &samples).unwrap();
    let surface = patch(&body);
    for i in 0..3 {
        for j in 0..4 {
            let local = surface.evaluate(i as f64 / 2., j as f64 / 3.);
            let actual = body.placement.world_point(local).unwrap();
            close(
                actual,
                plane.point_at(4. * i as f64, j as f64) + plane.normal * (2. * samples[i * 4 + j]),
                1e-9,
            );
        }
    }
    validate(&body, 1e-8).unwrap();
    assert_eq!(body.edges.len(), 4);
    assert_eq!(body.vertices.len(), 4);
    let default = heightfield(BodyId("mound".into()), plane, 8., 3., 5, 5, 2., &[]).unwrap();
    close(
        patch(&default).evaluate(0.5, 0.5),
        Vec3::new(4., 1.5, 2.),
        1e-9,
    );
}

#[test]
fn wave5_planar_quadrilateral_degree_elevation_keeps_boundary_ids_and_slanted_outline() {
    use super::super::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};
    let corners = [[0., 0.], [5., 0.], [3., 4.], [0.5, 3.]];
    let profile = PlanarProfile {
        frame: Plane::from_origin_normal(Vec3::new(12., 8., -3.), Vec3::new(1., 2., -3.)),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    };
    let source = create_planar_srf(BodyId("quad".into()), &profile, 1e-9).unwrap();
    let elevated = change_surface_degree(&source, 3, 2).unwrap();
    let rebuilt = rebuild_surface(&source, 6, 5, 3, 2).unwrap();
    for body in [&elevated, &rebuilt] {
        assert_eq!(body.id, source.id);
        assert_eq!(body.faces[0].id, source.faces[0].id);
        assert_eq!(body.placement, source.placement);
        assert!(body
            .edges
            .iter()
            .all(|e| source.edges.iter().any(|old| e.id == old.id)));
        for v in &body.vertices {
            close(
                v.position,
                source
                    .vertices
                    .iter()
                    .find(|old| old.id == v.id)
                    .unwrap()
                    .position,
                1e-9,
            );
        }
        validate(body, 1e-8).unwrap();
        assert!(!tessellate(body, 0.02).unwrap().edge_segment_ids.is_empty());
    }
}
