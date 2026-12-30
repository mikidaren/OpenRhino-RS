use super::*;
use tomo_nurbs::brep::v2::{command::KernelCommandV2, BodyId, RigidPlacement};

fn entity(id: &str) -> ProgramBinding {
    ProgramBinding {
        native: Some(ProgramNativeSelector {
            kind: ProgramNativeKind::Entity,
            id: id.into(),
            body_id: None,
        }),
        ifc: None,
    }
}
fn req(
    id: &str,
    metric: ProgramMetric,
    min: f64,
    max: Option<f64>,
    tolerance: f64,
    bindings: Vec<ProgramBinding>,
) -> ProgramRequirement {
    ProgramRequirement {
        id: id.into(),
        label: id.into(),
        metric,
        target: ProgramTarget {
            min: Some(min),
            max,
            tolerance,
        },
        bindings,
        denominator_bindings: vec![],
    }
}
fn brief(requirements: Vec<ProgramRequirement>) -> ProgramBrief {
    ProgramBrief {
        schema: SCHEMA.into(),
        id: "brief".into(),
        title: "Program".into(),
        requirements,
        space_registry: vec![],
    }
}

#[test]
fn exact_body_face_volume_height_and_stale_binding_are_distinct() {
    let mut s = KernelSessionV2::new("program-test").unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("room".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 3.,
        height: 2.,
    })
    .unwrap();
    let body = s
        .body(&tomo_nurbs::brep::v2::command::EntityIdV2("room".into()))
        .unwrap();
    let face = body
        .faces
        .iter()
        .find(|f| matches!(&f.surface, Surface3D::Plane{frame} if frame.normal.z.abs()>0.999))
        .unwrap()
        .id
        .0
        .clone();
    let bind = entity("room");
    let floor = ProgramBinding {
        native: Some(ProgramNativeSelector {
            kind: ProgramNativeKind::Face,
            id: face,
            body_id: Some("room".into()),
        }),
        ifc: None,
    };
    let brief = brief(vec![
        req(
            "netVolume",
            ProgramMetric::VolumeM3,
            24.,
            Some(24.),
            0.,
            vec![bind.clone(), bind.clone()],
        ),
        req(
            "floor",
            ProgramMetric::FloorAreaM2,
            12.,
            Some(12.),
            1e-9,
            vec![floor.clone(), floor],
        ),
        req(
            "height",
            ProgramMetric::HeightM,
            2.,
            Some(2.),
            0.,
            vec![bind.clone()],
        ),
        req(
            "invalidFloor",
            ProgramMetric::FloorAreaM2,
            12.,
            None,
            0.,
            vec![bind],
        ),
        req(
            "missing",
            ProgramMetric::VolumeM3,
            1.,
            None,
            0.,
            vec![entity("deleted")],
        ),
        req("unlanded", ProgramMetric::FloorAreaM2, 1., None, 0., vec![]),
    ]);
    let saved = s.export_checkpoint_json().unwrap();
    let report = evaluate_program_brief(&s, &brief, &[]).unwrap();
    assert_eq!(report.rows[0].status, ProgramStatus::Pass);
    assert_eq!(report.rows[0].measured.unwrap().lower, 24.);
    assert_eq!(report.rows[1].status, ProgramStatus::Pass);
    assert_eq!(report.rows[2].measured.unwrap().lower, 2.);
    assert_eq!(report.rows[3].status, ProgramStatus::Unverified);
    assert!(report.rows[3].measured.is_none());
    assert_eq!(report.rows[4].status, ProgramStatus::Unverified);
    assert_eq!(report.rows[5].status, ProgramStatus::Unlanded);
    assert_eq!(report.unlanded_requirements, vec!["unlanded"]);
    assert!(report.unassigned_native_roots.is_empty());
    assert_eq!(s.export_checkpoint_json().unwrap(), saved);
}

#[test]
fn malformed_ranges_and_interval_boundary_do_not_claim_compliance() {
    let invalid = brief(vec![req(
        "a",
        ProgramMetric::HeightM,
        4.,
        Some(2.),
        0.,
        vec![],
    )]);
    assert!(validate_program_brief(&invalid).is_err());
    let t = ProgramTarget {
        min: Some(10.),
        max: Some(20.),
        tolerance: 0.,
    };
    assert_eq!(
        status(
            &t,
            ProgramInterval {
                lower: 9.,
                upper: 11.
            }
        ),
        ProgramStatus::Unverified
    );
    assert_eq!(
        status(
            &t,
            ProgramInterval {
                lower: 8.,
                upper: 9.
            }
        ),
        ProgramStatus::Fail
    );
    assert_eq!(
        status(
            &t,
            ProgramInterval {
                lower: 10.,
                upper: 20.
            }
        ),
        ProgramStatus::Pass
    );
}
