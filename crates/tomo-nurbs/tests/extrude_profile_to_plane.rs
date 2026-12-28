use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd},
    measure::volume_centroid,
    session::KernelSessionV2,
    sweep_extrude::{PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, ShellKind,
};

fn profile(points: &[[f64; 2]]) -> PlanarProfile {
    PlanarProfile {
        frame: Plane::xy(),
        outer: points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(&start, &end)| ProfileSegment::Line { start, end })
            .collect(),
        holes: vec![],
    }
}

#[test]
fn nominal_nondyadic_slope_shared_edge_closed_topology_cold_history() {
    let mut s = KernelSessionV2::new("plane-target").unwrap();
    let target = [
        Vec3::new(0., 0., 2.),
        Vec3::new(1., 0., 2.5),
        Vec3::new(0., 1., 2.25),
    ];
    let footprints = [
        [[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        [[1., 0.], [2., 0.], [1.8, 1.], [1., 1.]],
    ];
    for (i, points) in footprints.iter().enumerate() {
        let id = format!("column-{i}");
        let cmd = Cmd::ExtrudeProfileToPlane {
            id: BodyId(id.clone()),
            profile: profile(points),
            direction: Vec3::unit_z(),
            target_points: target,
        };
        let wire = serde_json::to_string(&cmd).unwrap();
        s.execute(serde_json::from_str(&wire).unwrap()).unwrap();
        let b = s.body(&EntityIdV2(id)).unwrap();
        assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        validate(b, 1e-8).unwrap();
        let expected = if i == 0 { 2.375 } else { 2.5616666666666665 };
        assert!((volume_centroid(b, 1e-8).unwrap().volume - expected).abs() < 1e-8);
        assert!(b.vertices.iter().all(|v| v.position.z == 0.
            || (v.position.z - 2. - 0.5 * v.position.x - 0.25 * v.position.y).abs() < 1e-12));
    }
    let first = s.body(&EntityIdV2("column-0".into())).unwrap().clone();
    let second = s.body(&EntityIdV2("column-1".into())).unwrap().clone();
    let shared = first
        .vertices
        .iter()
        .filter(|v| v.position.x == 1.)
        .map(|v| v.position)
        .collect::<Vec<_>>();
    assert_eq!(shared.len(), 4);
    assert!(shared
        .iter()
        .all(|p| second.vertices.iter().any(|v| v.position == *p)));
    assert!(second
        .vertices
        .iter()
        .any(|v| v.position.x == 1.8 && v.position.y == 1. && (v.position.z - 3.15).abs() < 1e-12));
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    assert_eq!(cold.body(&EntityIdV2("column-1".into())).unwrap(), &second);
    cold.execute(Cmd::Undo {}).unwrap();
    assert!(cold.body(&EntityIdV2("column-1".into())).is_err());
    assert_eq!(cold.body(&EntityIdV2("column-0".into())).unwrap(), &first);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&EntityIdV2("column-1".into())).unwrap(), &second);
}
