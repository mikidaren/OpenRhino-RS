//! Native exact surfaces → closed trims → Boolean, with an independent prism oracle.
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{
        CapSolidMemberV2, EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelLocalPlaneV2,
        KernelOutputV2, PreviewLeaseV2, SubobjectTargetV2,
    },
    extra_surface_ops::ExtraSurfaceOpV2,
    measure,
    session::{session_document::AuthoredProfileV2, ExactReplacementV2, KernelSessionV2},
    sweep_extrude::ProfileSegment,
    tessellate, validate, BodyId, BrepBodyV2, Curve3D, ShellKind, Surface3D,
};

const TOL: f64 = 1e-9;
const HEIGHT: f64 = 2.5;

fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}

fn body_id(name: &str) -> BodyId {
    BodyId(name.into())
}

fn preview(s: &mut KernelSessionV2, edit: Cmd, output_id: &str) -> (PreviewLeaseV2, BrepBodyV2) {
    let checkpoint = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    let result = s
        .execute(Cmd::Preview {
            owner: "surface-prism-oracle".into(),
            base_revision: revision,
            edit: Box::new(edit),
        })
        .unwrap();
    assert_eq!(result.revision, revision);
    let KernelOutputV2::Preview { lease, change } = result.output else {
        panic!("expected a native preview");
    };
    assert_eq!(change.upserted, vec![id(output_id)]);
    let KernelEntityV2::Body { body } = s.preview_entity(&lease, &id(output_id)).unwrap().unwrap()
    else {
        panic!("expected a native body in the preview");
    };
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    (lease, body.clone())
}

fn commit(s: &mut KernelSessionV2, lease: PreviewLeaseV2, expected: &BrepBodyV2) {
    let revision = s.revision();
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        revision + 1
    );
    assert_eq!(s.body(&EntityIdV2::from(&expected.id)).unwrap(), expected);
}

fn create(sources: &[EntityIdV2], prefix: &str) -> Cmd {
    Cmd::ExtraSurfaceOp {
        op: ExtraSurfaceOpV2::CreateSolid {
            sources: sources.iter().map(|p| body_id(&p.0)).collect(),
        },
        output_prefix: prefix.into(),
        layer: None,
        object_ids: None,
    }
}

fn assert_prism(b: &BrepBodyV2, through_hole: bool) {
    validate::validate(b, TOL).unwrap();
    assert!(matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer));
    assert!(b
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. })));
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            panic!("edge is not an exact straight master");
        };
        for (v, p) in [(&e.start, start), (&e.end, end)] {
            assert!(b
                .vertices
                .iter()
                .any(|x| &x.id == v && x.position.distance(p) <= TOL));
        }
        let uses = b
            .coedges
            .iter()
            .filter(|u| u.edge == e.id)
            .collect::<Vec<_>>();
        let [a, z] = uses.as_slice() else {
            panic!("closed edge must have exactly two uses");
        };
        assert_ne!(a.orientation, z.orientation);
        assert_eq!(a.twin.as_ref(), Some(&z.id));
        assert_eq!(z.twin.as_ref(), Some(&a.id));
    }
    let face_chi = b
        .faces
        .iter()
        .map(|f| 1 - f.inner_loops.len() as isize)
        .sum::<isize>();
    let chi = b.vertices.len() as isize - b.edges.len() as isize + face_chi;
    assert_eq!(chi, if through_hole { 0 } else { 2 });
    if !through_hole {
        assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
        let display = tessellate::tessellate(b, 1e-4).unwrap();
        assert_eq!(
            display
                .triangle_face_ids
                .iter()
                .collect::<BTreeSet<_>>()
                .len(),
            6
        );
        assert_eq!(
            display
                .edge_segment_ids
                .iter()
                .collect::<BTreeSet<_>>()
                .len(),
            12
        );
    }

    // A 3×3 rectangle and a right triangle of legs 1 and 3. The hole removes
    // a 1×1×H prism and two unit squares, while adding four vertical walls.
    let stock_volume = 10.5 * HEIGHT;
    let stock_area = 21. + HEIGHT * (10. + 10f64.sqrt());
    let stock_centroid = Vec3::new(37. / 21., 10. / 7., HEIGHT / 2.);
    let (volume, area, centroid) = if through_hole {
        let hole_center = Vec3::new(1.5, 1., HEIGHT / 2.);
        (
            stock_volume - HEIGHT,
            stock_area - 2. + 4. * HEIGHT,
            (stock_centroid * stock_volume - hole_center * HEIGHT) * (1. / (stock_volume - HEIGHT)),
        )
    } else {
        (stock_volume, stock_area, stock_centroid)
    };
    let measured = measure::measure(b).unwrap();
    assert!(measured.volume > 0.);
    assert!((measured.volume - volume).abs() <= TOL, "{measured:?}");
    assert!((measured.area - area).abs() <= TOL, "{measured:?}");
    assert!(measured.centroid.distance(centroid) <= TOL, "{measured:?}");
}

#[test]
fn nonrectangular_faces_sew_cap_and_boolean_without_synthesizing_a_box() {
    let mut s = KernelSessionV2::new("native-trapezoidal-well").unwrap();
    let footprint = [[0., 0.], [4., 0.], [3., 3.], [0., 3.]];
    s.execute(Cmd::ExtrudeProfile {
        id: body_id("author"),
        profile: AuthoredProfileV2 {
            frame: Plane::xy().try_into().unwrap(),
            outer: footprint
                .into_iter()
                .zip(footprint.into_iter().cycle().skip(1))
                .map(|(start, end)| ProfileSegment::Line { start, end })
                .collect(),
            holes: vec![],
        },
        displacement: Vec3::new(0., 0., HEIGHT),
    })
    .unwrap();
    let authored = s.body(&id("author")).unwrap().clone();
    let mut panels = Vec::new();
    let mut horizontal = Vec::new();
    let mut no_top = Vec::new();
    for (slot, i) in [2, 5, 3, 0, 4, 1].into_iter().enumerate() {
        let name = id(&format!("panel-{slot}"));
        s.execute(Cmd::ExtractSubobject {
            source: SubobjectTargetV2::Face {
                body: id("author"),
                face: authored.faces[i].id.clone(),
            },
            output_id: name.clone(),
            world_displacement: Vec3::zero(),
            layer: None,
            object_id: None,
        })
        .unwrap();
        let panel = s.body(&name).unwrap();
        let top = panel.vertices.iter().all(|v| v.position.z == HEIGHT);
        if !top {
            no_top.push(name.clone());
        }
        if top || panel.vertices.iter().all(|v| v.position.z == 0.) {
            horizontal.push(name.clone());
        }
        panels.push(name);
    }
    assert_eq!((horizontal.len(), no_top.len()), (2, 5));

    let before = s.export_checkpoint_json().unwrap();
    for (sources, prefix) in [(&horizontal, "disconnected"), (&no_top, "still-open")] {
        assert!(s.execute(create(sources, prefix)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }

    let (lease, from_faces) = preview(&mut s, create(&panels, "from-faces"), "from-faces_1");
    assert!(s.entity(&id("from-faces_1")).is_none());
    assert_prism(&from_faces, false); // V=26.25, not the 30 m³ bounding box.
    assert_eq!(from_faces.placement, authored.placement);
    assert!(from_faces
        .vertices
        .iter()
        .all(|v| authored.vertices.iter().any(|p| p.position == v.position)));
    commit(&mut s, lease, &from_faces);
    assert!(panels.iter().all(|p| s.entity(p).is_some()));

    let xy = Plane::xy();
    let (lease, joined) = preview(
        &mut s,
        Cmd::ReplaceExact {
            edit: ExactReplacementV2::Join {
                sources: no_top.clone(),
                result: id("from-cap"),
                chart: KernelLocalPlaneV2 {
                    origin: xy.origin,
                    x_axis: xy.x_axis,
                    y_axis: xy.y_axis,
                    normal: xy.normal,
                },
                closed: false,
                object_ids: vec![],
            },
        },
        "from-cap",
    );
    assert!(matches!(joined.shells.as_slice(), [shell] if shell.kind == ShellKind::Open));
    assert_eq!(
        joined.coedges.iter().filter(|u| u.twin.is_none()).count(),
        4
    );
    commit(&mut s, lease, &joined);
    assert!(no_top.iter().all(|p| s.entity(p).is_none()));

    let (lease, capped) = preview(
        &mut s,
        Cmd::CapSolids {
            members: vec![CapSolidMemberV2 {
                body: joined.id,
                face_prefix: "top-rim".into(),
            }],
        },
        "from-cap",
    );
    assert_prism(&capped, false);
    commit(&mut s, lease, &capped);

    for (i, stock) in [from_faces, capped].into_iter().enumerate() {
        let tool_id = body_id(&format!("hole-tool-{i}"));
        let mut frame = Plane::xy();
        frame.origin = Vec3::new(1., 0.5, -0.5);
        s.execute(Cmd::Box {
            id: tool_id.clone(),
            placement: frame.try_into().unwrap(),
            width: 1.,
            depth: 1.,
            height: 4.,
        })
        .unwrap();
        let tool = s.body(&EntityIdV2::from(&tool_id)).unwrap().clone();
        let (lease, cut) = preview(
            &mut s,
            Cmd::Boolean {
                operation: BooleanOpV2::Difference,
                left: stock.id.clone(),
                right: tool_id.clone(),
            },
            &stock.id.0,
        );
        assert_prism(&cut, true); // V=23.75 and genus 1.
        commit(&mut s, lease, &cut);
        assert!(s.entity(&EntityIdV2::from(&tool_id)).is_none());

        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-prism",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&stock.id)).unwrap(), &stock);
        assert_eq!(cold.body(&EntityIdV2::from(&tool_id)).unwrap(), &tool);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&cut.id)).unwrap(), &cut);
    }
}
