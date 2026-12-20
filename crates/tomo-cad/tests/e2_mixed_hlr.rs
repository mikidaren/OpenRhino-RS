//! Independent integer-geometry oracle for the same output that goes to the
//! SVG/DXF writers. No mesh, production disk solver or sampled curve is used
//! to derive the expected intervals.
use tomo_cad::{
    exact_drafting_export::{export_exact_make2d_dxf, export_exact_make2d_svg},
    CadUnits,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    primitives::create_cylinder,
    projection::{project_body_edges_exact, ProjectedCurve, ProjectionFrame, ProjectionView},
    projection_hlr::{classify_projected_edges, Visibility},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, BrepV2Error, RigidPlacement, Surface3D,
};

const TOL: f64 = 1e-9;
fn sheet(id: &str, corners: [[f64; 2]; 4], z: f64) -> BrepBodyV2 {
    create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., z),
                ..Plane::xy()
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        TOL,
    )
    .unwrap()
}
fn cylinder() -> BrepBodyV2 {
    create_cylinder(
        BodyId("drum".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.,
        4.,
    )
    .unwrap()
}

#[test]
fn e2_mixed_hlr_exact_vector_receipt_and_witness() {
    let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
    let drum = cylinder();
    let panel = sheet("panel", [[0., 2.], [6., 2.], [6., 4.], [0., 4.]], 6.);
    let model = sheet("trace", [[-8., 3.], [8., 3.], [8., 4.], [-8., 4.]], -2.);
    let world = |x| view.project_point(Vec3::new(x, 3., -2.)).unwrap();
    let edge=project_body_edges_exact(&model,&view,TOL).unwrap().into_iter().find(|e|
      matches!(e.curve,ProjectedCurve::Line { start, end } if start==world(-8.) && end==world(8.))
    ).unwrap();
    let edges = std::slice::from_ref(&edge);
    let masks = [drum, panel];
    let spans = classify_projected_edges(edges, &masks, &view, TOL).unwrap();
    // Cylinder is x²+y²≤25. At y=3 the cut coordinates x=±4 are
    // exact by 3²+4²=5². The planar panel contributes [0,6].
    let expected_x = [-8, -4, 0, 4, 6, 8];
    assert_eq!(spans.len(), expected_x.len() - 1);
    for (span, pair) in spans.iter().zip(expected_x.windows(2)) {
        assert_eq!(
            (span.interval.min, span.interval.max),
            ((pair[0] + 8) as f64 / 16., (pair[1] + 8) as f64 / 16.)
        );
        assert_eq!((&span.body, &span.edge), (&model.id, &edge.edge));
        // Twice the interior midpoint is an integer. Query the *source*
        // equations for every depth, then match actual face provenance.
        let xx = pair[0] + pair[1];
        let mut want = vec![];
        if xx * xx + 6 * 6 < 10 * 10 {
            want.extend([("drum", 0), ("drum", 4)]);
        }
        if 0 < xx && xx < 12 {
            want.push(("panel", 6));
        }
        let mut got = vec![];
        for owner in &span.occluders {
            let b = masks.iter().find(|b| b.id == owner.body).unwrap();
            let f = b.faces.iter().find(|f| f.id == owner.face).unwrap();
            let Surface3D::Plane { frame } = f.surface else {
                panic!("unowned curved boundary credited with filled area")
            };
            assert!([0., 4., 6.].contains(&frame.origin.z));
            got.push((b.id.0.as_str(), frame.origin.z as i32));
        }
        got.sort();
        assert_eq!(got, want);
        assert_eq!(
            span.visibility,
            if want.is_empty() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            }
        );
    }
    let svg = export_exact_make2d_svg(&view, edges, &spans).unwrap();
    let dxf = export_exact_make2d_dxf(&view, edges, &spans, CadUnits::Meters).unwrap();
    assert_eq!(svg.matches("<line ").count(), 5);
    assert_eq!(dxf.matches("\nLINE\n").count(), 5);
    let [drum, panel] = masks;
    let reversed = classify_projected_edges(edges, &[panel, drum], &view, TOL).unwrap();
    assert_eq!(spans, reversed);
    if let Some(dir) = std::env::var_os("TOMO_E2_MIXED_HLR_WITNESSES") {
        let d = std::path::PathBuf::from(dir);
        std::fs::write(d.join("axial-panel-chord.svg"), svg).unwrap();
        std::fs::write(d.join("axial-panel-chord.dxf"), dxf).unwrap();
    }
}

#[test]
fn e2_mixed_hlr_nonrepresentable_secant_never_rounds() {
    let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
    let model = sheet("trace", [[-8., 1.], [8., 1.], [8., 2.], [-8., 2.]], -2.);
    let world = |x| view.project_point(Vec3::new(x, 1., -2.)).unwrap();
    let edge=project_body_edges_exact(&model,&view,TOL).unwrap().into_iter().find(|e|
      matches!(e.curve,ProjectedCurve::Line { start, end } if start==world(-8.) && end==world(8.))
    ).unwrap();
    // x²=24 has no rational roots. A chordal or rounded fit would give a
    // valid-looking drawing with wrong interval endpoints.
    assert!(matches!(
        classify_projected_edges(&[edge], &[cylinder()], &view, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
            | Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
