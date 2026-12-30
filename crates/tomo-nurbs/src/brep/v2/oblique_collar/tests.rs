use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as C, KernelOutputV2},
    measure,
    session::KernelSessionV2,
    tessellate, validate,
};

#[derive(serde::Deserialize)]
struct Fixture {
    commands: [C; 2],
    expected: Expected,
}
#[derive(serde::Deserialize)]
struct Expected {
    volume: f64,
    area: f64,
    centroid: Vec3,
    euler: isize,
}
const FIX: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../corpus/failures/kernel/push-pull-oblique-curved-cap-inward-normal.json"
));
const T: f64 = 1e-9;

#[test]
fn oblique_collar_public_cut_preserves_actual_material_and_persists() {
    let Fixture {
        commands: [make, edit],
        expected,
    } = serde_json::from_str(FIX).unwrap();
    let mut s = KernelSessionV2::new("oblique-clip").unwrap();
    s.execute(make).unwrap();
    let id = EntityIdV2("stock".into());
    let before = s.body(&id).unwrap().clone();
    let bytes = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let preview = |s: &mut KernelSessionV2| {
        let cmd = C::Preview {
            owner: "clip".into(),
            base_revision: rev,
            edit: Box::new(edit.clone()),
        };
        let receipt = s.execute(cmd).unwrap();
        assert_eq!(receipt.revision, rev);
        let KernelOutputV2::Preview { lease, change } = receipt.output else {
            panic!("real preview")
        };
        (lease, change)
    };
    let (lease, _) = preview(&mut s);
    s.execute(C::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), bytes);
    let (lease, change) = preview(&mut s);
    assert_eq!(s.export_checkpoint_json().unwrap(), bytes);
    let native = s
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(change.upserted, [id.clone()]);
    assert_eq!(change.topology.split.len(), 4);
    assert_eq!(native.placement, before.placement);
    assert!(matches!(native.shells.as_slice(),[x] if x.kind==ShellKind::Outer && x.faces.len()==9));
    let (v, e, f) = (
        native.vertices.len(),
        native.edges.len(),
        native.faces.len(),
    );
    assert_eq!((v, e, f), (11, 18, 9)); // genuine retained cylinder with two authorized chart divisions
    assert_eq!(v as isize - e as isize + f as isize, expected.euler);
    let stock_arc = before
        .edges
        .iter()
        .find(|x| matches!(x.curve,Curve3D::Arc{frame,..} if frame.origin.z==0.))
        .unwrap();
    assert_eq!(
        native.edges.iter().find(|x| x.id == stock_arc.id),
        Some(stock_arc)
    );
    let proof = certify(&native, T).unwrap();
    // Independent circle-plane equations for the two irrational contacts.
    // At z=1.25 the stock center is (5/8,5/16); x=1 and y=1/2
    // are the two cutter walls. These are not projected approximations.
    let contact_y = Vec3::new(0.625 + 1015_f64.sqrt() / 16., 0.5, 1.25);
    let contact_x = Vec3::new(1., 0.3125 + 247_f64.sqrt() / 8., 1.25);
    for q in [contact_y, contact_x] {
        assert!(native
            .vertices
            .iter()
            .any(|p| p.position.distance(q) < 2e-14));
    }
    for e in &proof.edges[16..] {
        let edge = native.edges.iter().find(|x| &x.id == e).unwrap();
        let Curve3D::NurbsCurve { curve } = &edge.curve else {
            panic!("true elliptic intersection master")
        };
        let k = usize::from(*e == proof.edges[17]);
        for i in 0..=48 {
            let p = curve
                .evaluate(edge.domain.min + (edge.domain.max - edge.domain.min) * i as f64 / 48.);
            let z = p.z / 2.;
            assert!(((p.x - z).powi(2) + (p.y - z * 0.5).powi(2) - 4.).abs() < 4e-14);
            assert!([p.y - 0.5, p.x - 1.][k].abs() < 2e-14);
        }
    }
    let actual = measure::measure(&native).unwrap();
    assert!((actual.volume - expected.volume).abs() < 2e-9, "{actual:?}");
    // Keep the existing corpus tolerance against the OCCT integral.
    // Its surface integration has a 3.26e-9 residual against 45-digit
    // direct quadrature of the ruled side and the two cutter planes.
    assert!((actual.area - expected.area).abs() < 2e-8, "{actual:?}");
    assert!(
        (actual.area - 21.195544894982936).abs() < 2e-11,
        "{actual:?}"
    );
    assert!(
        actual.centroid.distance(expected.centroid) < 2e-9,
        "{actual:?}"
    );
    let display = tessellate::tessellate(&native, 0.001).unwrap();
    assert!(native
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
    assert!(native
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));
    s.execute(C::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), rev + 1);
    let after = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("oblique-clip-cold", &after).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &native);
    cold.execute(C::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &before);
    cold.execute(C::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &native);

    let mut reorder = native.clone();
    reorder.faces.reverse();
    reorder.edges.reverse();
    reorder.vertices.reverse();
    reorder.coedges.reverse();
    reorder.loops.reverse();
    for l in &mut reorder.loops {
        l.coedges.rotate_left(1);
    }
    validate::validate(&reorder, T).unwrap();
    let conic = reorder
        .edges
        .iter_mut()
        .find(|e| e.id == proof.edges[16])
        .unwrap();
    let Curve3D::NurbsCurve { curve } = &mut conic.curve else {
        unreachable!()
    };
    curve.control_points[1].pos.y += 0.01;
    assert!(validate::validate(&reorder, T).is_err());
}

#[test]
fn oblique_collar_not_fitted_to_fixture_dimensions() {
    let Fixture {
        commands: [make, edit],
        ..
    } = serde_json::from_str(FIX).unwrap();
    let C::ExtrudeProfile {
        id, mut profile, ..
    } = make
    else {
        panic!("source command")
    };
    let C::PushPullWithMode { target, mode, .. } = edit else {
        panic!("modify command")
    };
    // Unrelated run: different station and both oblique components.
    profile.frame = RigidPlacement::try_from(Plane {
        origin: Vec3::new(-1.25, 2.5, 0.125),
        ..profile.frame.frame()
    })
    .unwrap();
    let mut s = KernelSessionV2::new("second-oblique-clip").unwrap();
    s.execute(C::ExtrudeProfile {
        id,
        profile,
        displacement: Vec3::new(0.625, 0.875, 3.),
    })
    .unwrap();
    s.execute(C::PushPullWithMode {
        target,
        mode,
        signed_distance: -1.25,
    })
    .unwrap();
    let native = s.body(&EntityIdV2("stock".into())).unwrap();
    let actual = measure::measure(native).unwrap();
    // OCCT 7.8.1.1 independent BRepAlgoAPI_Cut, Gauss/Kronrod 1e-12,
    // triangulation disabled: same material despite different subdivision.
    assert!(
        (actual.volume - 6.237750394624164).abs() < 2e-9,
        "{actual:?}"
    );
    assert!((actual.area - 28.27874112372879).abs() < 2e-9, "{actual:?}");
    assert!(
        (actual.area - 28.278741124838206).abs() < 2e-11,
        "{actual:?}"
    );
    assert!(
        actual.centroid.distance(Vec3::new(
            -0.2109516757920676,
            3.608243833807843,
            1.1539328779949296
        )) < 2e-9,
        "{actual:?}"
    );
    let d = tessellate::tessellate(native, 0.0005).unwrap();
    assert!(native
        .faces
        .iter()
        .all(|f| d.triangle_face_ids.contains(&f.id)));
}
