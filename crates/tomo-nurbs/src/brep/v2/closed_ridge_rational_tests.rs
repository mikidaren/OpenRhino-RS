use super::*;
use crate::brep::v2::validate::closed_ridge_cert_tests::fixture;

fn rational(body: &BrepBodyV2) -> Check<BoundedRationalClosedRidgeProof> {
    let links = Links::build(body)?;
    topo_invariants(body, &links)?;
    certify_rational(body, &links, 1e-9)
}

#[test]
fn exact_three_halves_mid_has_two_global_graphs_and_one_authored_ridge() {
    let body = fixture(1.5);
    let out = rational(&body).unwrap();
    assert!(out
        .projected_jacobian_lower
        .iter()
        .all(|&j| j > 1.27999999999999 && j <= 1.28));
    let edge = &body.edges[out.geometry.ridge_edge];
    let Curve3D::NurbsCurve { curve } = &edge.curve else {
        panic!("certified ridge must retain its actual rational master");
    };
    assert_eq!(curve.control_points[1].weight, 1.5);
    let quarter = curve.evaluate(0.25);
    assert!(quarter.distance(Vec3::new(11. / 19., 1., 85. / 38.)) < 1e-12);

    // Do not accidentally broaden any operation consuming the existing proof.
    let links = Links::build(&body).unwrap();
    topo_invariants(&body, &links).unwrap();
    assert!(certify(&body, &links, 1e-9).is_err());
    crate::brep::v2::validate::validate(&body, 1e-9).unwrap();
}

#[test]
fn rational_ridge_refuses_one_ulp_on_owner_or_master() {
    let positive = fixture(1.5);
    let proof = rational(&positive).unwrap().geometry;

    let mut altered = positive.clone();
    let Surface3D::NurbsSurface { surface } = &mut altered.faces[proof.south_face].surface else {
        panic!("south owner must be a tensor panel");
    };
    surface.control_points[3].pos.z = surface.control_points[3].pos.z.next_up();
    assert!(rational(&altered).is_err());

    let mut altered = positive.clone();
    let Surface3D::NurbsSurface { surface } = &mut altered.faces[proof.north_face].surface else {
        panic!("north owner must be a tensor panel");
    };
    surface.control_points[2].weight = 1.5_f64.next_up();
    assert!(rational(&altered).is_err());

    let mut altered = positive.clone();
    let Curve3D::NurbsCurve { curve } = &mut altered.edges[proof.ridge_edge].curve else {
        panic!("ridge must retain its actual rational master");
    };
    curve.control_points[1].weight = 1.5_f64.next_down();
    assert!(rational(&altered).is_err());

    let mut altered = positive;
    let Surface3D::NurbsSurface { surface } = &mut altered.faces[proof.south_face].surface else {
        panic!("south owner must be a tensor panel");
    };
    surface.control_points[1].weight = 1.0_f64.next_up();
    assert!(rational(&altered).is_err());
}

#[test]
fn closed_ridge_rejects_a_different_authored_homogeneous_gauge_without_repair() {
    let mut b = fixture(1.5);
    for f in &mut b.faces {
        if let Surface3D::NurbsSurface { surface } = &mut f.surface {
            for p in &mut surface.control_points {
                p.weight *= 2.;
            }
        }
    }
    for e in &mut b.edges {
        if let Curve3D::NurbsCurve { curve } = &mut e.curve {
            for p in &mut curve.control_points {
                p.weight *= 2.;
            }
        }
    }
    // Uniform projective scaling leaves the mathematical surface unchanged,
    // but this exact ingestion profile never rewrites an authored gauge.
    assert!(matches!(crate::brep::v2::validate::validate(&b, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { operation: "closed_ridge", reason })
            if reason.contains("only the exact certified")));
}
