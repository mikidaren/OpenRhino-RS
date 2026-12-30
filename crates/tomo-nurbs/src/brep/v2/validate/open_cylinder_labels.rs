//! A legacy name cannot weaken finite analytic trim verification or claim volume.
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd},
    extra_surface_ops::{
        mass_properties as legacy_mass_properties, EXTRA_SRF_NURBS_SHELL, EXTRA_SRF_SOLID_SHELL,
    },
    measure::{measure, spline_area_bounds, volume_centroid},
    session::KernelSessionV2,
    tessellate::tessellate,
    validate::validate,
    PCurve2D, ShellId, ShellKind,
};

const TOL: f64 = 1e-9;

#[test]
fn legal_named_open_cylinder_has_its_area_and_picks_but_no_volume() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../corpus/failures/kernel/offset-cylinder-open-whole.json"
    ))
    .unwrap();
    let input: Cmd = serde_json::from_value(fixture["commands"][0].clone()).unwrap();
    let mut seed = KernelSessionV2::new("genuine-open-cylinder-input").unwrap();
    seed.execute(input).unwrap();
    let id = EntityIdV2("offset-cylinder-open-quarter".into());
    let source = seed.body(&id).unwrap().clone();
    // A typed control cage is not an analytic cylinder even when its
    // persisted fields look like a valid open-cylinder B-Rep.
    let mut wrong_schema = source.clone();
    wrong_schema.schema = crate::brep::v2::BrepSchemaV2::SubD(
        crate::brep::v2::SubdCageMetaV2 {
            mode: crate::brep::v2::SubdDisplayModeV2::Smooth,
            creases: vec![],
        },
    );
    assert!(validate(&wrong_schema, TOL).is_err());
    assert!(tessellate(&wrong_schema, TOL).is_err());
    let mut wrong_session = KernelSessionV2::new("wrong-cage-schema").unwrap();
    let before = wrong_session.export_checkpoint_json().unwrap();
    assert!(wrong_session.execute(Cmd::ImportBrep{
        archive: serde_json::to_string(&wrong_schema).unwrap(),
    }).is_err());
    assert_eq!(wrong_session.export_checkpoint_json().unwrap(),before);
    for marker in [EXTRA_SRF_NURBS_SHELL, EXTRA_SRF_SOLID_SHELL] {
        let mut body = source.clone();
        body.shells[0].id = ShellId(marker.into());
        assert_eq!(body.shells[0].kind, ShellKind::Open);
        let mut session = KernelSessionV2::new("named-finite-open-cylinder").unwrap();
        session
            .execute(Cmd::ImportBrep {
                archive: serde_json::to_string(&body).unwrap(),
            })
            .unwrap();
        assert_eq!(session.body(&id).unwrap(), &body);
        validate(&body, TOL).unwrap();

        let area = spline_area_bounds(&body, TOL, 1e-10).unwrap();
        let expected = 0.9375 * 1.4375 * std::f64::consts::FRAC_PI_2;
        assert!(area.lower <= expected && expected <= area.upper);
        let display = tessellate(&body, 1e-4).unwrap();
        assert!(!display.triangle_face_ids.is_empty());
        assert!(display
            .triangle_face_ids
            .iter()
            .all(|f| f == &body.faces[0].id));
        assert!(body
            .edges
            .iter()
            .all(|e| display.edge_segment_ids.contains(&e.id)));
        assert!(measure(&body).is_err());
        assert!(legacy_mass_properties(&body).is_err());
        assert!(volume_centroid(&body, TOL).is_err());

        // Keep the real support, edges, topology and name. A changed UV
        // endpoint no longer owns the verified rectangular domain.
        let PCurve2D::Line { end, .. } = &mut body.coedges[0].pcurve else {
            panic!("expected first directed trim")
        };
        end[0] += 0.125;
        assert!(validate(&body, TOL).is_err());
        assert!(tessellate(&body, 1e-4).is_err());
        assert!(spline_area_bounds(&body, TOL, 1e-10).is_err());
        let before = session.export_checkpoint_json().unwrap();
        // Exercise strict import in a new session to avoid a duplicate-ID
        // error being mistaken for a trim rejection.
        let mut rejected = KernelSessionV2::new("forged-cylinder-trim").unwrap();
        let empty = rejected.export_checkpoint_json().unwrap();
        assert!(rejected
            .execute(Cmd::ImportBrep {
                archive: serde_json::to_string(&body).unwrap(),
            })
            .is_err());
        assert_eq!(rejected.export_checkpoint_json().unwrap(), empty);
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
    }
}
