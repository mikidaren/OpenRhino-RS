use super::*;
use crate::brep::v2::{primitives,BodyId};
fn v(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn close(a:Vec3,b:Vec3){assert!((a-b).length()<1e-8,"{a:?} {b:?}");}
#[test]
fn inclined_points_and_lines_match_an_independent_rational_witness(){
    let goal=v(7.,4.,2.);let w=v(3.,4.,0.);let dir=Direction::new(w,goal).unwrap();
    close(dir.point(v(1.,2.,4.)).unwrap(),v(1.+78./25.,2.+104./25.,4.));
    let line=Curve3D::Line{start:v(-3.,2.,1.),end:v(4.,-2.,3.)};
    let Curve3D::Line{start,end}=dir.curve(&line,Anchor::Min).unwrap() else{panic!()};
    close(start,v(-3.+114./25.,2.+152./25.,1.));
    close(end,v(4.+114./25.,-2.+152./25.,3.));
    let reverse=Direction::new(w*(-2.),goal).unwrap();
    let Curve3D::Line{start:r,end:s}=reverse.curve(&line,Anchor::Max).unwrap() else{panic!()};
    close(start,r);close(end,s);
}
#[test]
fn true_round_cylinder_support_and_irrational_circle_amplitude(){
    let goal=v(7.,4.,0.);let d=Direction::new(v(3.,4.,0.),goal).unwrap();
    let p=RigidPlacement::try_from(Plane{origin:v(3.,-2.,0.),..Plane::xy()}).unwrap();
    let b=primitives::create_cylinder(BodyId("col".into()),p,2.,5.).unwrap();
    let mut out=d.body(&b,Anchor::Min).unwrap();
    close(out.placement.frame().origin,v(3.+138./25.,-2.+184./25.,0.));out.placement=b.placement;assert_eq!(out,b);
    let c=Curve3D::Circle{frame:Plane::xy(),radius:1.};let oblique=Direction::new(v(1.,1.,1.),Vec3::zero()).unwrap();
    let Curve3D::Circle{frame,radius}=oblique.curve(&c,Anchor::Max).unwrap() else{panic!()};
    let a=-2f64.sqrt()/3.;close(frame.origin,v(a,a,a));assert_eq!(radius,1.);assert_eq!(frame.x_axis,Vec3::unit_x());
}
#[test]
fn invalid_direction_and_unresolvable_final_survey_position_do_not_claim_success(){
    assert!(Direction::new(Vec3::zero(),Vec3::zero()).is_err());
    assert!(Direction::new(v(f64::INFINITY,1.,0.),Vec3::zero()).is_err());
    let d=Direction::new(v(1.,1.,0.),v(1e15,2.,0.)).unwrap();
    assert!(d.point(v(1e15,1.99,0.)).is_err());
}

#[test]
fn cardinal_line_900_mm_rounds_only_authored_axis_within_existing_tolerance(){
    let axis=KernelTransformAxisV2::X;
    for native_x in [1.,1e16] {
        let width=if native_x==1.{3.}else{4.};
        let src=Curve3D::Line{start:v(native_x,-2.,3.),end:v(native_x+width,2.,5.)};
        let Curve3D::Line{start,end}=align_cardinal_curve_checked(&src,axis,Anchor::Min,0.9).unwrap() else{panic!()};
        assert_eq!(start,v(0.9,-2.,3.));
        assert_eq!(end,v(0.9+width,2.,5.));
        assert!(((end-start).x-width).abs()<=GEOMETRY_TOLERANCE);
        let Curve3D::Line{start,end}=align_cardinal_curve_checked(&src,axis,Anchor::Center,0.9).unwrap() else{panic!()};
        assert!((0.5*(start.x+end.x)-0.9).abs()<=GEOMETRY_TOLERANCE);
    }
}

#[test]
fn cardinal_circle_keeps_analytic_frame_radius_and_certified_anchor(){
    let frame=Plane{origin:v(10.,3.,7.),..Plane::xy()};
    let c=Curve3D::Circle{frame,radius:2.};
    let Curve3D::Circle{frame:after,radius}=align_cardinal_curve_checked(
        &c,KernelTransformAxisV2::X,Anchor::Max,0.9,
    ).unwrap() else{panic!()};
    assert!((after.origin.x+radius-0.9).abs()<=GEOMETRY_TOLERANCE);
    assert_eq!(radius,2.);
    assert_eq!(after,Plane{origin:v(after.origin.x,3.,7.),..frame});
    let Curve3D::Circle{frame:after,radius}=align_cardinal_curve_checked(
        &c,KernelTransformAxisV2::Z,Anchor::Min,0.9,
    ).unwrap() else{panic!()};
    assert_eq!(radius,2.);
    assert_eq!(after,Plane{origin:v(10.,3.,0.9),..frame});
}

#[test]
fn cardinal_alignment_still_rejects_truly_unrepresentable_placement(){
    let line=Curve3D::Line{start:v(0.,0.,0.),end:v(3.,0.,0.)};
    assert!(align_cardinal_curve_checked(
        &line,KernelTransformAxisV2::X,Anchor::Min,2f64.powi(54),
    ).is_err());
}

#[test]
fn cardinal_align_retains_open_and_closed_weighted_linear_supports() {
    use crate::{ControlPoint, NurbsCurve};
    for closed in [false, true] {
        let first = v(2., -3., 7.);
        let points = [first, v(9., 5., 2.), v(5., 1., 6.), if closed { first } else { v(6., 3., 4.) }];
        let controls = points.into_iter().zip([1.25, 0.75, 1.5, 1.25])
            .map(|(p, w)| ControlPoint::new(p, w)).collect();
        let original = NurbsCurve::new(1, vec![0., 0., 0.25, 1.75, 4., 4.], controls, closed).unwrap();
        let source = Curve3D::NurbsCurve { curve: original.clone() };
        for (axis, k, anchor, from) in [
            (KernelTransformAxisV2::X, 0, Anchor::Min, 2.),
            (KernelTransformAxisV2::Y, 1, Anchor::Center, 1.),
            (KernelTransformAxisV2::Z, 2, Anchor::Max, 7.),
        ] {
            let target = 0.9;
            let Curve3D::NurbsCurve { curve: moved } = align_cardinal_curve_checked(&source, axis, anchor, target).unwrap() else { panic!() };
            assert_eq!((moved.degree, moved.closed, &moved.knots), (1, closed, &original.knots));
            for (a, b) in original.control_points.iter().zip(&moved.control_points) {
                assert_eq!(a.weight.to_bits(), b.weight.to_bits());
                let (a, b) = (xyz(a.pos), xyz(b.pos));
                for j in 0..3 {
                    if j == k {
                        assert!((b[j] - (target + (a[j] - from))).abs() <= GEOMETRY_TOLERANCE);
                    } else {
                        assert_eq!(a[j].to_bits(), b[j].to_bits());
                    }
                }
            }
        }
        // At this target binary64 spacing is 4 m; a real 7 m span cannot
        // survive within the existing nanometre placement tolerance.
        assert!(align_cardinal_curve_checked(&source, KernelTransformAxisV2::X, Anchor::Min, 2f64.powi(54)).is_err());
    }
}

#[test]
fn cardinal_arc_uses_trimmed_extrema_on_the_preserved_analytic_support() {
    let xy = Plane { origin: v(11., -5., 3.), ..Plane::xy() };
    let tilted = Plane { origin: xy.origin, x_axis: v(0.6, 0., 0.8), y_axis: v(0., 1., 0.), normal: v(-0.8, 0., 0.6) };
    let radius = 2.;
    for (frame, axis, k, a, b, anchor, offset) in [
        (xy, KernelTransformAxisV2::X, 0, -0.5, 0.75, Anchor::Max, radius),
        (xy, KernelTransformAxisV2::X, 0, 0.4, 1.2, Anchor::Min, radius * 1.2_f64.cos()),
        (xy, KernelTransformAxisV2::Y, 1, 0.4, 1.2, Anchor::Center, radius * (0.4_f64.sin() + 1.2_f64.sin()) * 0.5),
        (xy, KernelTransformAxisV2::Z, 2, 0.4, 1.2, Anchor::Min, 0.),
        (tilted, KernelTransformAxisV2::X, 0, TAU - 0.4, TAU + 0.7, Anchor::Center, radius * 0.6 * (1. + 0.7_f64.cos()) * 0.5),
        (tilted, KernelTransformAxisV2::Z, 2, -TAU + 2.6, -TAU + 4., Anchor::Min, -radius * 0.8),
    ] {
        let range = ParameterRange { min: a, max: b };
        let source = Curve3D::Arc { frame, radius, angles: range };
        let Curve3D::Arc { frame: moved, radius: r, angles } = align_cardinal_curve_checked(&source, axis, anchor, 0.9).unwrap() else { panic!() };
        assert_eq!((moved.x_axis, moved.y_axis, moved.normal, r, angles), (frame.x_axis, frame.y_axis, frame.normal, radius, range));
        for (i, (a, b)) in xyz(moved.origin).into_iter().zip(xyz(frame.origin)).enumerate() {
            if i == k { assert!((a + offset - 0.9).abs() <= GEOMETRY_TOLERANCE); }
            else { assert_eq!(a.to_bits(), b.to_bits()); }
        }
    }
    let surveyed = Curve3D::Arc { frame: xy, radius: 1e7, angles: ParameterRange { min: -0.5, max: 0.75 } };
    let Curve3D::Arc { frame, radius: r, .. } = align_cardinal_curve_checked(&surveyed, KernelTransformAxisV2::X, Anchor::Max, 0.9).unwrap() else { panic!() };
    assert!((frame.origin.x + r - 0.9).abs() <= GEOMETRY_TOLERANCE);
    let arc = Curve3D::Arc { frame: xy, radius, angles: ParameterRange { min: 0.4, max: 1.2 } };
    assert!(align_cardinal_curve_checked(&arc, KernelTransformAxisV2::X, Anchor::Min, 2f64.powi(54)).is_err());
}

#[test]
fn oblique_align_preserves_trimmed_arc_and_uses_actual_native_extrema() {
    use crate::brep::v2::{command::{EntityIdV2,KernelCommandV2,KernelEntityV2},session::KernelSessionV2};
    use serde_json::json;
    fn exec(s:&mut KernelSessionV2,c:serde_json::Value) {
        s.execute(serde_json::from_value::<KernelCommandV2>(c).unwrap()).unwrap();
    }
    let frame=Plane{origin:v(1.2,-0.8,2.),..Plane::xy()};
    let direction=v(3.,4.,5.);
    let reference=v(0.9,0.,0.);
    let angles=crate::brep::v2::ParameterRange{min:0.4,max:1.2};
    let relief=|t:f64|2.*(3.*t.cos()+4.*t.sin());
    let lo=relief(angles.min).min(relief(angles.max));
    let hi=10.; // atan2(4,3) is strictly inside the owned trim.
    for (anchor,exact_support) in [("min",lo),("max",hi),("center",(lo+hi)*0.5)] {
        let mut session=KernelSessionV2::new("oblique-arc").unwrap();
        let id=EntityIdV2("arc".into());
        exec(&mut session,json!({"type":"arc","id":id,"placement":frame,"radius":2.,"angles":angles}));
        let original=session.entity(&id).unwrap().clone();
        exec(&mut session,json!({"type":"transform_batch","targets":[{"kind":"entity","id":id}],
            "transform":{"kind":"align_along","world_direction":direction,"world_reference":reference,"anchor":anchor}}));
        let actual=session.entity(&id).unwrap().clone();
        let KernelEntityV2::Curve{curve:Curve3D::Arc{frame:moved,radius,angles:trim},..}=&actual else{panic!()};
        let delta=moved.origin-frame.origin;
        let t=-(direction.dot(frame.origin-reference)+exact_support)/direction.dot(direction);
        assert!((delta-direction*t).length()<1e-8);
        assert!((direction.dot(moved.origin-reference)+exact_support).abs()<1e-8);
        assert_eq!(*moved,Plane{origin:moved.origin,..frame});
        assert_eq!(*radius,2.);
        assert_eq!(*trim,angles);
        assert_eq!(session.revision(),2);
        let bytes=session.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold",&bytes).unwrap();
        assert_eq!(cold.entity(&id),Some(&actual));
        exec(&mut cold,json!({"type":"undo"}));
        assert_eq!(cold.entity(&id),Some(&original));
        exec(&mut cold,json!({"type":"redo"}));
        assert_eq!(cold.entity(&id),Some(&actual));
    }
}

#[test]
fn oblique_align_centers_large_symmetric_arc_with_exact_projection_coefficients() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::{session_batch_types::BatchTargetV2, KernelSessionV2},
    };

    let mut session = KernelSessionV2::new("large-symmetric-arc").unwrap();
    let id = EntityIdV2("arc".into());
    let frame = Plane::xy();
    let radius = 2_f64.powi(32);
    let angles = ParameterRange { min: -0.4, max: 0.4 };
    session.execute(KernelCommandV2::Arc {
        id: id.clone(), placement: RigidPlacement::try_from(frame).unwrap(), radius, angles,
    }).unwrap();
    assert!(matches!(session.entity(&id),
        Some(KernelEntityV2::Curve { curve: Curve3D::Arc { frame: source, radius: r, angles: trim }, .. })
        if (*source, *r, *trim) == (frame, radius, angles)));

    // The normalized projected relief is r*sin(t), monotone and odd over
    // this trim. Its extrema average to zero, so the required move is (0,1,1).
    let step = v(0., 1., 1.);
    session.execute(KernelCommandV2::TransformBatch {
        targets: vec![BatchTargetV2::Entity { id: id.clone() }],
        transform: BatchTransformV2::AlignAlong {
            world_direction: step, world_reference: step, anchor: Anchor::Center,
        },
    }).unwrap();
    let Some(KernelEntityV2::Curve { curve: Curve3D::Arc { frame: after, radius: r, angles: trim }, .. })
        = session.entity(&id) else { panic!("must keep the original native arc") };
    assert_eq!((Plane { origin: frame.origin, ..*after }, *r, *trim), (frame, radius, angles));
    assert_eq!(after.origin.x, 0.);
    assert_eq!(after.origin.y, after.origin.z);
    assert!((step.dot(after.origin-step) / step.length()).abs() <= GEOMETRY_TOLERANCE);
    assert_eq!(session.revision(), 2);
}

#[test]
fn oblique_near_half_turn_certifies_peak_membership_without_loosening_tolerance() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::KernelSessionV2, ParameterRange,
    };
    use serde_json::json;

    let half_start: f64 = -1.2246467991473532e-16;
    let half_end = std::f64::consts::PI;
    let peak = 4.0_f64.atan2(3.);
    let endpoint = peak - 1e-5;
    let near_full_end = -0.1 + std::f64::consts::TAU - 1e-6;
    let rotated = Plane {
        origin: v(0., 0., 0.),
        x_axis: v(0., 1., 0.),
        y_axis: v(-1., 0., 0.),
        normal: v(0., 0., 1.),
    };
    let relief = |t: f64| 2. * (3. * t.cos() + 4. * t.sin());
    let cases = [
        (Plane::xy(), v(0.,1.,1.), half_start, half_end, "min", 2.*half_start.sin()),
        (rotated, v(-1.,0.,1.), half_start, half_end, "min", 2.*half_start.sin()),
        (rotated, v(1.,0.,-1.), half_start, half_end, "max", -2.*half_start.sin()),
        (Plane::xy(), v(3.,4.,5.), peak-0.5, endpoint, "max", relief(endpoint)),
        (Plane::xy(), v(3.,4.,5.), peak-0.5, peak, "max", 10.),
        (Plane::xy(), v(3.,4.,5.), peak-0.5, peak+1e-5, "max", 10.),
        (Plane::xy(), v(3.,4.,5.), -0.1, near_full_end, "center", 0.),
    ];
    for (frame, direction, min, max, anchor, support) in cases {
        let mut session = KernelSessionV2::new("near-half-turn").unwrap();
        let id = EntityIdV2("arc".into());
        let angles = ParameterRange { min, max };
        let cmd = |j| serde_json::from_value::<KernelCommandV2>(j).unwrap();
        session.execute(cmd(json!({"type":"arc","id":id,"placement":frame,
            "radius":2.,"angles":angles}))).unwrap();
        let reference = v(1.,2.,3.);
        session.execute(cmd(json!({"type":"transform_batch",
            "targets":[{"kind":"entity","id":id}],"transform":{"kind":"align_along",
            "world_direction":direction,"world_reference":reference,"anchor":anchor}}))).unwrap();
        let KernelEntityV2::Curve { curve: Curve3D::Arc { frame: after, radius, angles: trim }, .. }
            = session.entity(&id).unwrap() else { panic!("must preserve the analytic arc") };
        let unit_residual = (direction.dot(after.origin-reference)+support).abs()/direction.length();
        assert!(unit_residual <= GEOMETRY_TOLERANCE, "{anchor} {angles:?} residual {unit_residual:e}");
        assert_eq!((radius,trim),(&2.,&angles));
        assert_eq!(Plane{origin:frame.origin,..*after},frame);
        assert_eq!(session.revision(),2);
    }

    let arc=Curve3D::Arc { frame: Plane::xy(), radius:2.,
        angles: ParameterRange { min: half_start, max: half_end } };
    // Required displacement is half a metre per component, far below an
    // ULP on both axes at this world origin; cannot jointly meet the anchor
    // and preserve the requested direction.
    let dir=Direction::new(v(0.,1.,1.),v(0.,2f64.powi(54),-2f64.powi(54))).unwrap();
    let far=Curve3D::Arc{frame:Plane{origin:v(0.,2f64.powi(54),-2f64.powi(54)),..Plane::xy()},
        radius:2.,angles:ParameterRange{min:half_start,max:half_end}};
    assert!(dir.curve(&far, Anchor::Max).is_err());
    assert!(Direction::new(v(0.,1.,1.),Vec3::zero()).unwrap().curve(&arc,Anchor::Max).is_ok());
}
