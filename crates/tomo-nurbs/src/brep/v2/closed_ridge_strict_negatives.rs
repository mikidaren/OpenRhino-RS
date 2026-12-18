// Add to the independently authored fixture (next to main.rs), via:
// #[cfg(test)]
// #[path = "closed_ridge_strict_negatives.rs"]
// mod closed_ridge_strict_negatives;
// Production validation assertions are future milestone gates. They must not
// be counted as tests until the unmodified closed-roof carrier is admitted.
use super::*;
use crate::brep::v2::{validate::validate, BrepV2Error, WeightedUv};

const TOL: f64 = 1e-9;

fn strict_archive(b: &BrepBodyV2) -> BrepBodyV2 {
    let data = serde_json::to_string(b).unwrap();
    let decoded = decode_v2_json(&data).unwrap();
    assert_eq!(
        &decoded, b,
        "must be structurally readable before validation"
    );
    decoded
}

fn ridge_control_ulp_delta(original: &BrepBodyV2) -> BrepBodyV2 {
    let mut negative = original.clone();
    let f = negative
        .faces
        .iter_mut()
        .find(|f| f.id.0 == "roof:s")
        .unwrap();
    let Surface3D::NurbsSurface { surface } = &mut f.surface else {
        panic!("expected independent south panel");
    };
    // x-major 3x2 control grid. Index 3 is (u control 1, south v=1),
    // on the interior coefficient of the shared edge, not at either endpoint.
    let ridge_controls = [1, 3, 5].map(|k| surface.control_points[k].pos);
    assert_eq!(
        ridge_controls,
        [
            Vec3::new(0., 1., 2.),
            Vec3::new(1., 1., 2.5),
            Vec3::new(2., 1., 2.)
        ],
    );
    let control = &mut surface.control_points[3];
    control.pos.z = control.pos.z.next_up();
    assert_eq!(control.pos.z.to_bits(), 2.5f64.to_bits() + 1);
    // Same positive weights/knots: the two exact rational traces differ at
    // every 0<u<1 because the middle Bernstein contribution is nonzero.
    // Testing sampled evaluated f64 equality would hide that fact.
    let mut repaired = negative.clone();
    repaired.faces = original.faces.clone();
    assert_eq!(
        &repaired, original,
        "no topology, other face or master record changes"
    );
    negative
}

fn foreign_chart_with_endpoints_pinned(original: &BrepBodyV2) -> BrepBodyV2 {
    let mut negative = original.clone();
    let south_index = negative
        .coedges
        .iter()
        .position(|c| c.id.0 == "coedge:roof:s:2")
        .unwrap();
    let north_index = negative
        .coedges
        .iter()
        .position(|c| c.id.0 == "coedge:roof:n:0")
        .unwrap();
    let PCurve2D::Line {
        start: south_start,
        end: south_end,
        domain,
    } = negative.coedges[south_index].pcurve
    else {
        panic!("expected south linear authored chart");
    };
    let PCurve2D::Line {
        start: north_start,
        end: north_end,
        ..
    } = negative.coedges[north_index].pcurve
    else {
        panic!("expected north linear authored chart");
    };
    assert_eq!((south_start, south_end), ([1., 1.], [0., 1.]));
    assert_eq!((north_start, north_end), ([0., 0.], [1., 0.]));
    assert_eq!(negative.coedges[south_index].edge.0, RIDGE);
    assert_eq!(
        negative.coedges[south_index].twin.as_ref(),
        Some(&negative.coedges[north_index].id)
    );

    // Keep both endpoint values on the correct south boundary v=1, to
    // preserve exact physical endpoints. Borrow the midpoint parameter from
    // the north owner's v=0 chart. Degree 2 is needed: a straight UV line is
    // uniquely determined by its endpoints on this injective panel.
    let foreign_mid = [
        (north_start[0] + north_end[0]) / 2.,
        (north_start[1] + north_end[1]) / 2.,
    ];
    negative.coedges[south_index].pcurve = PCurve2D::NurbsCurve {
        degree: 2,
        knots: KU.to_vec(),
        control_points: [south_start, foreign_mid, south_end]
            .map(|position| WeightedUv {
                position,
                weight: 1.,
            })
            .to_vec(),
        domain,
    };
    let f = negative.faces.iter().find(|f| f.id.0 == "roof:s").unwrap();
    let Surface3D::NurbsSurface { surface } = &f.surface else {
        unreachable!()
    };
    assert_eq!(surface.evaluate(1., 1.), Vec3::new(2., 1., 2.));
    assert_eq!(surface.evaluate(0., 1.), Vec3::new(0., 1., 2.));
    // Quadratic UV at t=1/2 is (1/2,1/2); its interior is not the ridge.
    let wrong = surface.evaluate(0.5, 0.5);
    assert!(wrong.y < 0.6);
    let mut repaired = negative.clone();
    repaired.coedges[south_index].pcurve = original.coedges[south_index].pcurve.clone();
    assert_eq!(
        &repaired, original,
        "only one directed owner's chart changes"
    );
    negative
}

#[test]
fn closed_ridge_rejects_identical_endpoints_but_one_panel_control_one_ulp_off() {
    for w in [1.] {
        let original = fixture(w);
        audit_exact_authorship(&original, w);
        validate(&original, TOL).expect("positive closed ridge must first be supported");
        let negative = strict_archive(&ridge_control_ulp_delta(&original));
        assert!(
            matches!(
                validate(&negative, TOL),
                Err(BrepV2Error::InvalidGeometry { .. })
                    | Err(BrepV2Error::UnsupportedGeometry { .. })
            ),
            "an endpoint-only check must not certify a changed ridge coefficient",
        );
    }
}

#[test]
fn closed_ridge_rejects_foreign_interior_chart_even_with_pinned_physical_endpoints() {
    for w in [1.] {
        let original = fixture(w);
        audit_exact_authorship(&original, w);
        validate(&original, TOL).expect("positive closed ridge must first be supported");
        let negative = strict_archive(&foreign_chart_with_endpoints_pinned(&original));
        assert!(
            matches!(
                validate(&negative, TOL),
                Err(BrepV2Error::InvalidGeometry { .. })
                    | Err(BrepV2Error::UnsupportedGeometry { .. })
            ),
            "matching physical endpoints cannot prove this directed chart owns the ridge",
        );
    }
}
