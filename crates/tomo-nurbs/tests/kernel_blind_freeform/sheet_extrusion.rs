//! Exact hard-SubD conversion, then native sheet/face extrusion.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
    extra_subd_ops::ExtraSubdOpV2,
    measure, native_subd,
    session::{
        session_batch_types::{ExtrudeSourceOutputV2, ExtrudeSourceV2},
        supports_planar_sheet_extrusion, KernelSessionV2,
    },
    validate, BodyId, BrepBodyV2, Curve3D, ShellKind, SubdDisplayModeV2, Surface3D,
};
use tomo_subd::{edge_key, SubDMesh};

const TOL: f64 = 1e-9;
const HEIGHT: f64 = 2.5;
const WARP: f64 = 1. / (1_u64 << 33) as f64;
const UV: [[f64; 2]; 4] = [[0., 0.], [4., 0.], [3., 3.], [0., 3.]];

fn hard_sheet(s: &mut KernelSessionV2, prefix: &str, warp: f64) -> (BrepBodyV2, BrepBodyV2) {
    let mut cage = SubDMesh::new(prefix);
    // Three hard edges per corner are needed to pin the actual Catmull–
    // Clark limit. An isolated quad has only two and is not this fixture.
    cage.vertices = [-2., 0.]
        .into_iter()
        .flat_map(|z| UV.map(move |[x, y]| Vec3::new(x, y, z)))
        .collect();
    cage.vertices[6].z = warp;
    cage.faces = vec![
        vec![4, 5, 6, 7],
        vec![0, 3, 2, 1],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
    ];
    for ring in &cage.faces {
        for i in 0..4 {
            cage.creases
                .insert(edge_key(ring[i], ring[(i + 1) % 4]), 1.);
        }
    }
    let b = native_subd::from_cage(
        BodyId(format!("{prefix}-cage")),
        Plane::xy().try_into().unwrap(),
        &cage,
        SubdDisplayModeV2::Smooth,
    )
    .unwrap();
    s.import_bodies_atomic_at(s.revision(), vec![b.clone()])
        .unwrap();
    s.execute(Cmd::ExtraSubdOp {
        op: ExtraSubdOpV2::ToNurbs {
            sources: vec![b.id.clone()],
            delete_input: false,
            tolerance: TOL,
        },
        output_prefix: prefix.into(),
        layer: None,
        object_ids: None,
    })
    .unwrap();
    let sheet = s.body(&EntityIdV2(format!("{prefix}_1"))).unwrap().clone();
    assert_eq!(
        (sheet.vertices.len(), sheet.edges.len(), sheet.faces.len()),
        (4, 4, 1)
    );
    let Surface3D::NurbsSurface { surface } = &sheet.faces[0].surface else {
        panic!("expected the authored natural bilinear sheet");
    };
    assert_eq!(
        (
            surface.degree_u,
            surface.degree_v,
            surface.num_u,
            surface.num_v
        ),
        (1, 1, 2, 2)
    );
    assert_eq!(surface.evaluate(0.5, 0.5), Vec3::new(1.75, 1.5, warp / 4.));
    assert_eq!(surface.evaluate(1., 1.), Vec3::new(3., 3., warp));
    assert!(sheet
        .edges
        .iter()
        .all(|e| matches!(e.curve, Curve3D::NurbsCurve { .. })));
    (b, sheet)
}

fn scopes(sheet: &BrepBodyV2) -> [ExtrudeSourceV2; 2] {
    [
        ExtrudeSourceV2::Sheet {
            body: sheet.id.clone(),
        },
        ExtrudeSourceV2::Face {
            body: sheet.id.clone(),
            face: sheet.faces[0].id.clone(),
        },
    ]
}

fn extrusion(rows: Vec<(ExtrudeSourceV2, EntityIdV2)>) -> Cmd {
    Cmd::ExtrudeSourcesBatch {
        sources: rows
            .into_iter()
            .map(|(source, entity_id)| ExtrudeSourceOutputV2 {
                source,
                entity_id,
                object_id: None,
            })
            .collect(),
        world_displacement: Vec3::new(0., 0., HEIGHT),
        layer: None,
    }
}

fn assert_prism(b: &BrepBodyV2) {
    validate::validate(b, TOL).unwrap();
    assert!(matches!(b.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
    for i in 0..4 {
        let [u, v] = UV[i];
        let [x, y] = UV[(i + 1) % 4];
        for (a, z) in [
            (Vec3::new(u, v, 0.), Vec3::new(x, y, 0.)),
            (Vec3::new(u, v, HEIGHT), Vec3::new(x, y, HEIGHT)),
            (Vec3::new(u, v, 0.), Vec3::new(u, v, HEIGHT)),
        ] {
            let masters: Vec<_> = b.edges.iter().filter(|e| matches!(e.curve,
                Curve3D::Line { start, end } if (start == a && end == z) || (start == z && end == a)
            )).collect();
            let [e] = masters.as_slice() else {
                panic!("missing exact extrusion master");
            };
            let uses: Vec<_> = b.coedges.iter().filter(|c| c.edge == e.id).collect();
            let [left, right] = uses.as_slice() else {
                panic!("closed prism edge not paired");
            };
            assert_ne!(left.orientation, right.orientation);
            assert_eq!(left.twin.as_ref(), Some(&right.id));
            assert_eq!(right.twin.as_ref(), Some(&left.id));
        }
    }

    // Independent 3×3 rectangle plus 1×3/2 triangle and a vertical lift.
    let m = measure::measure(b).unwrap();
    assert!((m.volume - 26.25).abs() <= TOL);
    assert!((m.area - (21. + HEIGHT * (10. + 10_f64.sqrt()))).abs() <= TOL);
    assert!(
        m.centroid
            .distance(Vec3::new(37. / 21., 10. / 7., HEIGHT / 2.))
            <= TOL
    );
}

#[test]
fn hard_subd_natural_bilinear_sheet_extrudes_in_both_native_scopes() {
    let mut s = KernelSessionV2::new("native-hard-sheet-extrusion").unwrap();
    let (cage, sheet) = hard_sheet(&mut s, "hard", 0.);
    assert!(supports_planar_sheet_extrusion(&sheet));
    for (source, name) in scopes(&sheet)
        .into_iter()
        .zip(["whole-solid", "face-solid"])
    {
        let id = EntityIdV2(name.into());
        let before = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let r = s
            .execute(Cmd::Preview {
                owner: "hard-planar-sheet-oracle".into(),
                base_revision: revision,
                edit: Box::new(extrusion(vec![(source, id.clone())])),
            })
            .unwrap();
        assert_eq!(r.revision, revision);
        let KernelOutputV2::Preview { lease, change } = r.output else {
            panic!("missing exact preview");
        };
        assert_eq!(change.upserted, vec![id.clone()]);
        let KernelEntityV2::Body { body } = s.preview_entity(&lease, &id).unwrap().unwrap() else {
            panic!("missing extrusion in native preview");
        };
        let body = body.clone();
        assert_prism(&body);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert!(s.entity(&id).is_none());
        s.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(s.body(&id).unwrap(), &body);
        assert_eq!(s.body(&EntityIdV2::from(&sheet.id)).unwrap(), &sheet);
        assert_eq!(s.body(&EntityIdV2::from(&cage.id)).unwrap(), &cage);

        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-hard-sheet-extrusion",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert!(cold.entity(&id).is_none());
        assert_eq!(cold.body(&EntityIdV2::from(&sheet.id)).unwrap(), &sheet);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &body);
        assert_eq!(cold.body(&EntityIdV2::from(&sheet.id)).unwrap(), &sheet);
    }
}

#[test]
fn extrusion_rejects_a_nonzero_bilinear_warp_without_publishing_a_partial_batch() {
    let mut s = KernelSessionV2::new("native-warped-extrusion-refusal").unwrap();
    let (_, planar) = hard_sheet(&mut s, "planar", 0.);
    let (warped_cage, warped) = hard_sheet(&mut s, "warped", WARP);
    assert!(WARP < TOL && !supports_planar_sheet_extrusion(&warped));
    let before = s.export_checkpoint_json().unwrap();
    for source in scopes(&warped) {
        // The first valid member must not escape a failing batch.
        let valid = ExtrudeSourceV2::Sheet {
            body: planar.id.clone(),
        };
        for preview in [false, true] {
            let mut cmd = extrusion(vec![
                (valid.clone(), EntityIdV2("valid-operation".into())),
                (source.clone(), EntityIdV2("invalid-operation".into())),
            ]);
            if preview {
                cmd = Cmd::Preview {
                    owner: "warped-sheet-negative".into(),
                    base_revision: s.revision(),
                    edit: Box::new(cmd),
                };
            }
            assert!(s.execute(cmd).is_err());
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
            assert!(s.entity(&EntityIdV2("valid-operation".into())).is_none());
            assert!(s.entity(&EntityIdV2("invalid-operation".into())).is_none());
            assert_eq!(s.body(&EntityIdV2::from(&warped.id)).unwrap(), &warped);
            assert_eq!(
                s.body(&EntityIdV2::from(&warped_cage.id)).unwrap(),
                &warped_cage
            );
        }
    }
}
