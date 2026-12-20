use super::*;
use crate::brep::v2::{measure::volume_centroid, sweep_extrude::create_heightfield_solid};

#[test]
fn waveb_curved_closed_cap_oversize_window_preserves_uv_and_refuses_one_ulp_short() {
    let k = vec![0., 0., 0., 1., 1., 1.];
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        6. * j as f64,
                        3. + i as f64 + (i == 1 && j == 1) as u8 as f64,
                    ),
                    1.,
                )
            })
        })
        .collect();
    let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    let stock =
        create_heightfield_solid(id("window-stock"), Plane::xy(), 8., 12., &s, TOL).unwrap();
    let frame = Plane {
        origin: Vec3::new(8., 6., -2.),
        x_axis: Vec3::unit_z(),
        y_axis: -Vec3::unit_x(),
        normal: -Vec3::unit_y(),
    };
    let make = |v0, v1| {
        let uv = [[0., v0], [11., v0], [11., v1], [0., v1]];
        let p = PlanarProfile {
            frame,
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: uv[i],
                    end: uv[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        };
        create_planar_srf(id("window-cutter"), &p, TOL).unwrap()
    };
    let over = make(-1., 9.);
    let original = over.clone();
    let exact = make(0., 8.);
    let authored = over.faces[0].domain;
    assert_eq!(authored.v, ParameterRange { min: -1., max: 9. });
    assert!(intersect_nurbs_plane(&s, frame, authored).is_err());
    let cut = cut_closed(&stock, &over).unwrap().unwrap();
    let expected = cut_closed(&stock, &exact).unwrap().unwrap();
    assert_eq!(cut, expected);
    assert_eq!(over, original);
    assert_eq!(
        cut.cutter_window,
        SurfaceDomain {
            u: authored.u,
            v: ParameterRange { min: 0., max: 8. },
        }
    );
    assert_eq!(cut.section.plane_side, PlaneSeamDirection::VMaxToVMin);
    let PCurve2D::NurbsCurve {
        control_points: p, ..
    } = &cut.section.plane_pcurve
    else {
        panic!("lost spatial section chart");
    };
    assert_eq!(
        p.iter().map(|cp| cp.position).collect::<Vec<_>>(),
        [[5., 8.], [6.5, 4.], [7., 0.]]
    );
    for b in &cut.bodies {
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        assert!((volume_centroid(b, TOL).unwrap().volume - 592. / 3.).abs() < 1e-10);
    }
    // In the original chart the correct V=8 boundary is the real x=0 side.
    // Testing absolute UV avoids moving/renormalizing the authored rectangle.
    // Starting from zero keeps the one-ULP endpoint exact when the
    // generic profile computes its chart bounds as start + (end - start).
    let inside_limit = 8_f64.next_down();
    let short = make(0., inside_limit);
    assert_eq!(short.faces[0].domain.v.max, inside_limit);
    validate(&short, TOL).unwrap();
    let error = cut_closed(&stock, &short).unwrap_err();
    assert!(
        matches!(&error, BrepV2Error::UnsupportedGeometry { operation: OP, reason }
            if reason.contains("does not cover the complete material cap")),
        "wrong refusal for a truly short cutter: {error:?}"
    );
}
