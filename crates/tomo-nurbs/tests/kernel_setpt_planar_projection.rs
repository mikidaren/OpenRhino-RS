use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as C, KernelEntityV2, KernelOutputV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    validate::validate,
    BrepBodyV2, Curve3D, Orientation, PCurve2D, ShellKind, Surface3D,
};

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn verify(
    source: &BrepBodyV2,
    b: &BrepBodyV2,
    chart: Plane,
    pick: Vec3,
    area: f64,
    centroid: Vec3,
) {
    validate(b, 1e-9).unwrap();
    assert!(matches!(b.shells.as_slice(), [s] if s.kind==ShellKind::Open));
    assert_eq!(b.shells, source.shells);
    assert_eq!(b.loops, source.loops);
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (4, 4, 1));
    assert_eq!(b.faces[0].id.0, "base");
    let Surface3D::Plane { frame } = b.faces[0].surface else {
        panic!("analytic plane required")
    };
    assert!(
        (b.placement
            .world_vector(frame.normal)
            .unwrap()
            .dot(chart.normal))
        .abs()
            > 1. - 1e-12
    );
    let mut corners = vec![];
    for i in 0..4 {
        let old = source
            .vertices
            .iter()
            .find(|p| p.id.0 == format!("0:{i}:0"))
            .unwrap();
        let p = source.placement.world_point(old.position).unwrap();
        let nv = b.vertices.iter().find(|v| v.id == old.id).unwrap();
        let q = b.placement.world_point(nv.position).unwrap();
        assert!(
            ((q - pick).dot(chart.normal)).abs() < 1e-12,
            "selected normal coordinate"
        );
        assert!(
            ((q - p).dot(chart.x_axis)).abs() < 1e-12,
            "unselected x coordinate"
        );
        assert!(
            ((q - p).dot(chart.y_axis)).abs() < 1e-12,
            "unselected y coordinate"
        );
        corners.push(q);
        let old_edge = source
            .edges
            .iter()
            .find(|e| e.id.0 == format!("0:{i}:base"))
            .unwrap();
        let edge = b.edges.iter().find(|e| e.id == old_edge.id).unwrap();
        assert_eq!(
            (&edge.start, &edge.end, edge.domain),
            (&old_edge.start, &old_edge.end, old_edge.domain)
        );
        let Curve3D::Line { start, end } = edge.curve else {
            panic!("line boundary")
        };
        assert_eq!(start, nv.position);
        assert_eq!(
            end,
            b.vertices
                .iter()
                .find(|v| v.id == edge.end)
                .unwrap()
                .position
        );
    }
    let result = (corners[1] - corners[0])
        .cross(corners[3] - corners[0])
        .length();
    assert!((result - area).abs() < 1e-12, "area {result}");
    assert!(((corners[0] + corners[2]) * 0.5).distance(centroid) < 1e-12);
    for old in &source.coedges {
        let c = b.coedges.iter().find(|c| c.id == old.id).unwrap();
        assert_eq!(
            (&c.edge, &c.twin, c.orientation),
            (&old.edge, &old.twin, old.orientation)
        );
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            panic!("directed UV trim is a line")
        };
        let PCurve2D::Line {
            domain: prior_domain,
            ..
        } = old.pcurve
        else {
            unreachable!()
        };
        assert_eq!(domain, prior_domain);
        let edge = b.edges.iter().find(|e| e.id == c.edge).unwrap();
        let Curve3D::Line { start: a, end: z } = edge.curve else {
            unreachable!()
        };
        let (a, z) = if c.orientation == Orientation::Forward {
            (a, z)
        } else {
            (z, a)
        };
        assert!(frame.point_at(start[0], start[1]).distance(a) < 1e-12);
        assert!(frame.point_at(end[0], end[1]).distance(z) < 1e-12);
    }
}

#[derive(serde::Deserialize)]
struct Fixture {
    setup: Vec<C>,
    cases: Vec<Case>,
}
#[derive(serde::Deserialize)]
struct Case {
    name: String,
    chart: Plane,
    pick: Vec3,
    area: f64,
    centroid: Option<Vec3>,
    expected_rejection: bool,
    command: C,
}
fn fixture() -> Fixture {
    serde_json::from_str(include_str!("fixtures/setpt-tilted-planar-sheet.json")).unwrap()
}

fn create(setup: &[C]) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("setpt-planar-projection").unwrap();
    for command in setup {
        s.execute(command.clone()).unwrap();
    }
    let sheet = s.body(&id("sheet")).unwrap();
    assert_eq!(
        (sheet.vertices.len(), sheet.edges.len(), sheet.faces.len()),
        (4, 4, 1)
    );
    assert_eq!(sheet.faces[0].id.0, "base");
    validate(sheet, 1e-9).unwrap();
    s
}

#[test]
fn world_and_cplane_setpt_publish_real_projected_native_sheets_and_lines() {
    let fixture = fixture();
    for case in fixture
        .cases
        .into_iter()
        .filter(|case| !case.expected_rejection)
    {
        let mut s = create(&fixture.setup);
        let old_sheet = s.body(&id("sheet")).unwrap().clone();
        let old_line = s.entity(&id("witness-line")).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let reply = s
            .execute(C::Preview {
                owner: "setpt-public-projection".into(),
                base_revision: revision,
                edit: Box::new(case.command),
            })
            .unwrap_or_else(|e| panic!("{}: legal SetPt failed: {e}", case.name));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(reply.revision, revision);
        let KernelOutputV2::Preview { lease, .. } = reply.output else {
            panic!("native preview")
        };
        let expected_sheet = if let Some(centroid) = case.centroid {
            let Some(KernelEntityV2::Body { body }) =
                s.preview_entity(&lease, &id("sheet")).unwrap()
            else {
                panic!("native projected sheet")
            };
            verify(&old_sheet, body, case.chart, case.pick, case.area, centroid);
            body.clone()
        } else {
            old_sheet.clone()
        };
        let new_line = s
            .preview_entity(&lease, &id("witness-line"))
            .unwrap()
            .unwrap()
            .clone();
        let KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        } = &new_line
        else {
            panic!("native projected line")
        };
        for (p, q) in [(Vec3::zero(), *start), (Vec3::new(4., 1.2, 1.6), *end)] {
            assert!((q - case.pick).dot(case.chart.normal).abs() < 1e-12);
            assert!((q - p).dot(case.chart.x_axis).abs() < 1e-12);
            assert!((q - p).dot(case.chart.y_axis).abs() < 1e-12);
        }
        assert_eq!(
            s.execute(C::CommitPreview { lease }).unwrap().revision,
            revision + 1
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-setpt-sheet",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(cold.body(&id("sheet")).unwrap(), &expected_sheet);
        assert_eq!(cold.entity(&id("witness-line")).unwrap(), &new_line);
        cold.execute(C::Undo {}).unwrap();
        assert_eq!(cold.body(&id("sheet")).unwrap(), &old_sheet);
        assert_eq!(cold.entity(&id("witness-line")).unwrap(), &old_line);
        cold.execute(C::Redo {}).unwrap();
        assert_eq!(cold.body(&id("sheet")).unwrap(), &expected_sheet);
        assert_eq!(cold.entity(&id("witness-line")).unwrap(), &new_line);
    }
}

#[test]
fn rank_losing_setpt_keeps_the_whole_mixed_batch_atomic() {
    let fixture = fixture();
    let case = fixture
        .cases
        .into_iter()
        .find(|case| case.expected_rejection)
        .unwrap();
    let mut s = create(&fixture.setup);
    let revision = s.revision();
    let before = s.export_checkpoint_json().unwrap();
    let err = s
        .execute(C::Preview {
            owner: "setpt-real-collapse".into(),
            base_revision: revision,
            edit: Box::new(case.command.clone()),
        })
        .unwrap_err();
    assert!(matches!(err, KernelSessionErrorV2::Geometry(_)));
    assert!(err.to_string().contains("collapses"), "{err}");
    assert_eq!(s.revision(), revision);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert!(matches!(
        s.execute(case.command),
        Err(KernelSessionErrorV2::Geometry(_))
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
