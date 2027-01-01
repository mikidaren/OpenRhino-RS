use super::*;
use crate::{ControlPoint, NurbsCurve};
const T: f64 = 1e-9;
fn oval(clockwise: bool, decimal: bool, skew: bool) -> BrepBodyV2 {
    let mut p = [
        [2., 0.],
        [2., 0.5],
        [0.5, 1.5],
        [0., 1.5],
        [-0.5, 1.5],
        [-2., 0.5],
        [-2., 0.],
        [-2., -0.5],
        [-0.5, -1.5],
        [0., -1.5],
        [0.5, -1.5],
        [2., -0.5],
        [2., 0.],
    ];
    if clockwise {
        p.reverse();
    }
    let c = NurbsCurve::new(
        3,
        vec![
            0., 0., 0., 0., 1., 1., 1., 2., 2., 2., 3., 3., 3., 4., 4., 4., 4.,
        ],
        p.into_iter()
            .map(|q| {
                ControlPoint::new(
                    Vec3::new(
                        q[0] + if decimal { 0.15 } else { 0. },
                        q[1] + if decimal { 0.23 } else { 0. },
                        0.,
                    ),
                    1.,
                )
            })
            .collect(),
        true,
    )
    .unwrap();
    let d = if skew {
        Vec3::new(0.3, 0.7, 2.)
    } else {
        Vec3::new(0., 0., 2.)
    };
    crate::brep::v2::sweep_extrude::sweep_curve_wall(BodyId("cubic-wall".into()), &c, d, T).unwrap()
}
fn close(open: &BrepBodyV2) -> BrepBodyV2 {
    let edited = cap_all_planar_openings(open, "cubic-caps", T).unwrap();
    let b = edited.body;
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges, open.edges);
    assert_eq!(b.vertices, open.vertices);
    assert_eq!(b.placement, open.placement);
    assert!(b.coedges.iter().all(|r| r.twin.is_some()));
    assert_eq!(edited.evolution.created.len(), 12); // two faces, two loops, eight cap uses
    validate::validate(&b, T).unwrap();
    let proof = certified_bezier_prism(&b, T).unwrap();
    assert_eq!(proof.spans.len(), 4);
    assert_eq!(
        b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count(),
        8
    );
    let cold: BrepBodyV2 = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    validate::validate(&cold, T).unwrap();
    assert_eq!(cold, b);
    b
}
#[test]
fn actual_cubic_caps_preserve_every_native_master_for_both_windings() {
    for clockwise in [false, true] {
        let open = oval(clockwise, false, false);
        let closed = close(&open);
        let proof = certified_bezier_prism(&closed, T).unwrap();
        assert!(proof.spans.iter().all(|s| s.forward == !clockwise));
    }
}
#[test]
fn decimal_and_sheared_cubic_cap_remain_valid_under_arbitrary_thirty_degree_placement() {
    for (clockwise, decimal, skew) in [(false,true,false),(false,false,true),(false,true,true),(true,true,true)] {
        let open = oval(clockwise, decimal, skew);
        let moved = crate::brep::v2::transform::rotate_body(
            &open,
            Vec3::zero(),
            Vec3::new(1., 1., 1.),
            std::f64::consts::PI / 6.,
            T,
        )
        .unwrap()
        .body;
        close(&moved);
    }
}
#[test]
fn newly_minted_cap_id_rebranch_accepts_same_real_geometry() {
    let mut capped = close(&oval(false, false, false));
    let fid = certified_bezier_prism(&capped, T).unwrap().top;
    let f = capped.faces.iter_mut().find(|f| f.id == fid).unwrap();
    let new = FaceId("fresh-retired-cap-identity".into());
    f.id = new.clone();
    *capped.shells[0]
        .faces
        .iter_mut()
        .find(|f| **f == fid)
        .unwrap() = new.clone();
    let lid = f.outer_loop.clone().unwrap();
    let l = capped.loops.iter_mut().find(|l| l.id == lid).unwrap();
    let new_lid = LoopId("fresh-cap-loop".into());
    l.id = new_lid.clone();
    f.outer_loop = Some(new_lid);
    let cid = l.coedges[0].clone();
    let new_cid = CoedgeId("fresh-cap-coedge".into());
    l.coedges[0] = new_cid.clone();
    let c = capped.coedges.iter_mut().find(|c| c.id == cid).unwrap();
    c.id = new_cid.clone();
    let twin = c.twin.clone().unwrap();
    capped
        .coedges
        .iter_mut()
        .find(|c| c.id == twin)
        .unwrap()
        .twin = Some(new_cid);
    validate::validate(&capped, T).unwrap();
    assert_eq!(certified_bezier_prism(&capped, T).unwrap().top, new);
}
#[test]
fn tampered_cap_pole_or_original_rail_cannot_claim_certificate() {
    let b = close(&oval(false, false, false));
    let mut bad = b.clone();
    let PCurve2D::NurbsCurve { control_points, .. } = &mut bad
        .coedges
        .iter_mut()
        .find(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
        .unwrap()
        .pcurve
    else {
        unreachable!()
    };
    control_points[1].position[0] += 0.1;
    assert!(validate::validate(&bad, T).is_err());
    let mut bad = b.clone();
    let Curve3D::NurbsCurve { curve } = &mut bad
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
        .unwrap()
        .curve
    else {
        unreachable!()
    };
    curve.control_points[1].pos.x += 0.01;
    assert!(validate::validate(&bad, T).is_err());
}

#[test]
fn centered_weighted_ellipse_owns_six_exact_faces_draws_and_measures_after_cold_read() {
    let front = Plane {
        origin: Vec3::new(1., 3., 2.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let source = crate::nurbs_ellipse(front, 2., 1.).unwrap();
    let create = |distance| super::super::create_centered_curve_prism(
        BodyId("weighted-front".into()),source.clone(),front.normal,distance,T
    ).unwrap();
    let body = create(0.45);
    assert_eq!(body,create(-0.45));
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::NurbsSurface{..})).count(),4);
    assert!(body.coedges.iter().all(|c|c.twin.is_some()));
    let expected_weight = source.control_points[1].weight;
    let rails=body.edges.iter().filter_map(|e|match &e.curve{
        Curve3D::NurbsCurve{curve}=>Some(curve),_=>None
    }).collect::<Vec<_>>();
    assert_eq!(rails.len(),8);
    for edge in rails {
        assert_eq!(edge.degree,2);
        assert_eq!(edge.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),
            vec![1.,expected_weight,1.]);
    }
    let encoded = serde_json::to_string(&body).unwrap();
    let cold:BrepBodyV2=serde_json::from_str(&encoded).unwrap();
    assert_eq!(cold,body);
    validate::validate(&cold,T).unwrap();
    let mut tampered=cold.clone();
    let trim=tampered.coedges.iter_mut().find_map(|c|match &mut c.pcurve{
        PCurve2D::NurbsCurve{control_points,..}=>Some(control_points),_=>None
    }).unwrap();
    trim[1].weight*=0.9;
    assert!(validate::validate(&tampered,T).is_err());
    let display=crate::brep::v2::tessellate::tessellate(&cold,0.001).unwrap();
    assert!(body.faces.iter().all(|f|display.triangle_face_ids.contains(&f.id)));
    assert!(body.edges.iter().all(|e|display.edge_segment_ids.contains(&e.id)));
    let measure=crate::brep::v2::measure::measure(&cold).unwrap();
    let expected_volume=std::f64::consts::PI*2.*0.9;
    assert!((measure.volume-expected_volume).abs()<1e-8);
    assert!(measure.centroid.distance(front.origin)<1e-8);
    let area=crate::brep::v2::measure::spline_area_bounds(&cold,T,1e-5).unwrap();
    // 2πab + 0.9 * 4a E(1-b²/a²), independent ellipse perimeter integral.
    let expected_area=std::f64::consts::PI*4.+0.9*9.688_448_220_547_677;
    assert!(area.lower<=expected_area&&area.upper>=expected_area);
    let bounds=crate::brep::v2::measure::spline_bounds(&cold,T,1e-7).unwrap();
    for (k,want) in [-1.,2.55,1.].into_iter().enumerate(){
        assert!(bounds.min_lo[k]<=want && (bounds.min_hi[k]-want).abs()<1e-7);
    }
    for (k,want) in [3.,3.45,3.].into_iter().enumerate(){
        assert!(bounds.max_hi[k]>=want && (bounds.max_lo[k]-want).abs()<1e-7);
    }
}
