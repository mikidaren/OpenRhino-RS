use super::*;
use crate::brep::v2::{migrate::decode_v2_json, validate::validate};

const TOL: f64 = 1e-9;
fn station(y: f64, r: f64) -> crate::NurbsCurve {
    let p = [(-r, r, 1.), (0., 2. * r, 0.75), (r, r, 1.)]
        .map(|(x, z, w)| crate::ControlPoint::new(Vec3::new(x, y, z), w));
    crate::NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p.to_vec(), false).unwrap()
}
fn roof(y: f64) -> R<BrepBodyV2> {
    create_ruled_strip(
        BodyId("two ruled panels".into()),
        &[station(0., 2.), station(3., 3.), station(y, 2.5)],
        TOL,
    )
}

#[test]
fn ruled_strip_preserves_one_rational_edge_and_two_independent_uv_uses() {
    let b = roof(6.).unwrap();
    assert_eq!(
        (
            b.shells.len(),
            b.faces.len(),
            b.loops.len(),
            b.edges.len(),
            b.vertices.len(),
            b.coedges.len()
        ),
        (1, 2, 2, 7, 6, 8)
    );
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    let twin = b
        .coedges
        .iter()
        .filter(|c| c.twin.is_some())
        .collect::<Vec<_>>();
    assert_eq!(twin.len(), 2);
    assert_eq!(twin[0].edge, twin[1].edge);
    let e = b.edges.iter().find(|e| e.id == twin[0].edge).unwrap();
    let Curve3D::NurbsCurve { curve } = &e.curve else {
        panic!("lost rational master");
    };
    assert_eq!(e.domain, range(2., 6.));
    assert_eq!(curve, &station(3., 3.));
    let seam = Vec3::new(-48. / 29., 3., 114. / 29.);
    assert!(curve.evaluate(3.).distance(seam) < 1e-12);
    let ring = [0, 1].map(|i| {
        let Surface3D::NurbsSurface { surface: s } = &b.faces[i].surface else {
            panic!("lost panel");
        };
        s
    });
    assert!(ring[0].evaluate(3., 1.).distance(seam) < 1e-12);
    assert!(ring[1].evaluate(3., 0.).distance(seam) < 1e-12);
    assert!(
        ring[0]
            .evaluate(3., 0.5)
            .distance(Vec3::new(-40. / 29., 1.5, 95. / 29.))
            < 1e-12
    );
    assert!(
        ring[1]
            .evaluate(3., 0.5)
            .distance(Vec3::new(-44. / 29., 4.5, 209. / 58.))
            < 1e-12
    );
    let archive = serde_json::to_string(&b).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), b);
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(),
        archive
    );
    let mut permuted = b;
    permuted.faces.reverse();
    validate(&permuted, TOL).unwrap();
}

#[test]
fn ruled_strip_refuses_hidden_station_mismatch_or_overlapping_y_bands() {
    let b = roof(6.).unwrap();
    let mut changed = b.clone();
    let Surface3D::NurbsSurface { surface } = &mut changed.faces[1].surface else {
        panic!("expected panel");
    };
    surface.control_points[2].weight = 6.;
    surface.control_points[2].pos.z = 4.5;
    // Independent controls preserve end points AND the centre. Only full
    // basis/weight/control checks see the hidden quarter-span divergence.
    assert!(
        surface
            .evaluate(4., 0.)
            .distance(Vec3::new(0., 3., 30. / 7.))
            < 1e-12
    );
    assert!(
        surface
            .evaluate(3., 0.)
            .distance(Vec3::new(-12. / 23., 3., 96. / 23.))
            < 1e-12
    );
    assert!(
        matches!(validate(&changed,TOL),Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("exact poles, weights or knots"))
    );
    assert!(
        matches!(roof(1.),Err(BrepV2Error::UnsupportedGeometry{operation:"ruled_strip",reason}) if reason.contains("Y interval"))
    );
    let mut wrong_master = b.clone();
    let e = wrong_master
        .edges
        .iter_mut()
        .find(|e| e.id == b.coedges[2].edge)
        .unwrap();
    let Curve3D::NurbsCurve { curve } = &mut e.curve else {
        panic!("expected master");
    };
    curve.control_points[1].weight = curve.control_points[1].weight.next_up();
    assert!(
        matches!(validate(&wrong_master,TOL),Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("master has different exact"))
    );
    let mut wrong_chart = b;
    let c = &mut wrong_chart.coedges[4];
    let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
        panic!("expected seam UV");
    };
    start[1] = 1.;
    end[1] = 1.;
    assert!(
        matches!(validate(&wrong_chart,TOL),Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("chart does not belong"))
    );
}
