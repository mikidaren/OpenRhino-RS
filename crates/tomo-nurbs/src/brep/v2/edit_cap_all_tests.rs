use super::*;
use crate::brep::v2::{primitives::create_box, measure::measure, sweep_extrude::{create_extrude_profile_open,ProfileSegment::Line,PlanarProfile}};
const T:f64=1e-9;
fn rectangular(skew:bool)->BrepBodyV2{
    let p=[[0.15,0.23],[4.15,0.23],[4.15,3.23],[0.15,3.23]];
    let profile=PlanarProfile{frame:Plane::xy(),outer:(0..4).map(|i|Line{start:p[i],end:p[(i+1)%4]}).collect(),holes:vec![]};
    create_extrude_profile_open(BodyId("roof-wall".into()),&profile,if skew{Vec3::new(0.3,0.7,2.)}else{Vec3::new(0.,0.,2.)},T).unwrap()
}
fn close(b:&BrepBodyV2,prefix:&str)->BrepBodyV2{
    let edit=cap_all_planar_openings(b,prefix,T).unwrap();
    assert_eq!(edit.body.edges,b.edges);
    assert_eq!(edit.body.vertices,b.vertices);
    assert!(edit.body.coedges.iter().all(|c|c.twin.is_some()));
    assert_eq!(edit.body.shells[0].kind,ShellKind::Outer);
    crate::brep::v2::validate::validate(&edit.body,T).unwrap();
    let archive=serde_json::to_string(&edit.body).unwrap();
    let cold:BrepBodyV2=serde_json::from_str(&archive).unwrap();
    crate::brep::v2::validate::validate(&cold,T).unwrap();
    assert_eq!(cold,edit.body);
    edit.body
}
#[test]
fn all_caps_close_two_free_rings_of_decimal_and_skew_prisms(){
    for skew in [false,true]{
        let open=rectangular(skew);
        assert_eq!(open.faces.len(),4);
        let closed=close(&open,"new-cap");
        assert_eq!(closed.faces.len(),6);
        assert!((measure(&closed).unwrap().volume-24.).abs()<T*100.);
    }
}
#[test]
fn two_missing_opposite_box_faces_are_filled_at_once_and_body_can_be_edited(){
    let mut open=create_box(BodyId("box".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),4.,3.,2.).unwrap();
    let removed:BTreeSet<_>=open.faces[..2].iter().map(|f|f.id.clone()).collect();
    let loops:BTreeSet<_>=open.faces[..2].iter().flat_map(|f|f.outer_loop.iter().cloned()).collect();
    let coedges:BTreeSet<_>=open.loops.iter().filter(|l|loops.contains(&l.id)).flat_map(|l|l.coedges.clone()).collect();
    open.faces.retain(|f|!removed.contains(&f.id));
    open.loops.retain(|l|!loops.contains(&l.id));
    open.coedges.retain(|c|!coedges.contains(&c.id));
    for c in &mut open.coedges {if c.twin.as_ref().is_some_and(|id|coedges.contains(id)){c.twin=None;}}
    open.shells[0].faces.retain(|f|!removed.contains(f));
    open.shells[0].kind=ShellKind::Open;
    let closed=close(&open,"cap");
    let face=closed.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if frame.normal.z>0.99)).unwrap();
    let pushed=crate::brep::v2::edit::push_pull_face(&closed,&face.id,0.5,T).unwrap();
    assert!((measure(&pushed.body).unwrap().volume-30.).abs()<T*100.);
}
#[test]
fn rectangular_open_prism_with_cavity_caps_groups_inner_rings_as_holes(){
    let outer=[[0.,0.],[6.,0.],[6.,5.],[0.,5.]];
    let inner=[[2.,1.],[2.,3.],[4.,3.],[4.,1.]];
    let segments=|p:[[f64;2];4]|(0..4).map(|i|Line{start:p[i],end:p[(i+1)%4]}).collect();
    let profile=PlanarProfile{frame:Plane::xy(),outer:segments(outer),holes:vec![segments(inner)]};
    // Remove one annular cap; the other joins inner and outer walls into
    // one connected open shell with two physical planar free cycles.
    let mut open=crate::brep::v2::sweep_extrude::create_extrude_profile(BodyId("void".into()),&profile,Vec3::new(0.,0.,2.),T).unwrap();
    let removed:BTreeSet<_>=open.faces.iter().filter(|f|f.inner_loops.len()==1).take(1).map(|f|f.id.clone()).collect();
    let loops:BTreeSet<_>=open.faces.iter().filter(|f|removed.contains(&f.id)).flat_map(|f|f.outer_loop.iter().chain(&f.inner_loops).cloned()).collect();
    let coedges:BTreeSet<_>=open.loops.iter().filter(|l|loops.contains(&l.id)).flat_map(|l|l.coedges.clone()).collect();
    open.faces.retain(|f|!removed.contains(&f.id));
    open.loops.retain(|l|!loops.contains(&l.id));
    open.coedges.retain(|c|!coedges.contains(&c.id));
    for c in &mut open.coedges{if c.twin.as_ref().is_some_and(|id|coedges.contains(id)){c.twin=None;}}
    open.shells[0].faces.retain(|f|!removed.contains(f));open.shells[0].kind=ShellKind::Open;
    let closed=close(&open,"cap-hole");
    assert_eq!(closed.faces.iter().filter(|f|f.inner_loops.len()==1).count(),2);
    assert!((measure(&closed).unwrap().volume-52.).abs()<T);
}
#[test]
fn full_circle_uncapped_analytic_and_saved_rational_wall_cap_to_same_real_solid_volume(){
    use std::f64::consts::PI;
    let profile=PlanarProfile{frame:Plane::xy(),outer:vec![
        ProfileSegment::Arc{center:[0.,0.],radius:1.,start_angle:0.,sweep_angle:PI},
        ProfileSegment::Arc{center:[0.,0.],radius:1.,start_angle:PI,sweep_angle:PI},
    ],holes:vec![]};
    let open=create_extrude_profile_open(BodyId("round-wall".into()),&profile,Vec3::new(0.,0.,2.),T).unwrap();
    let solid=close(&open,"circle");
    assert!((measure(&solid).unwrap().volume-2.*PI).abs()<T*100.);
    let rational=crate::nurbs_ellipse(Plane::xy(),1.,1.).unwrap();
    let old=crate::brep::v2::sweep_extrude::sweep_curve_wall(BodyId("old-circle-wall".into()),&rational,Vec3::new(0.,0.,2.),T).unwrap();
    let capped=cap_all_planar_openings(&old,"cold-circle",T).unwrap().body;
    assert_eq!(old.vertices,capped.vertices);
    assert_eq!(old.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),capped.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
    assert!((measure(&capped).unwrap().volume-2.*PI).abs()<T*100.);
}
#[test]
fn inward_open_sheet_orientation_can_close_without_moving_a_vertex(){
    let mut open=rectangular(false);
    flip_single_shell(&mut open).unwrap();
    let closed=close(&open,"closed-inward-wall");
    assert!((measure(&closed).unwrap().volume-24.).abs()<T*100.);
}
#[test]
fn capped_nonconvex_l_wall_can_run_native_boolean_without_mesh_conversion(){
    use crate::brep::v2::{command::{KernelCommandV2,EntityIdV2},session::KernelSessionV2};
    use serde_json::json;
    let p=[[0.,0.],[4.,0.],[4.,1.],[1.,1.],[1.,3.],[0.,3.]];
    let profile=PlanarProfile{frame:Plane::xy(),outer:(0..p.len()).map(|i|Line{start:p[i],end:p[(i+1)%p.len()]}).collect(),holes:vec![]};
    let open=create_extrude_profile_open(BodyId("l-wall".into()),&profile,Vec3::new(0.,0.,2.),T).unwrap();
    let closed=close(&open,"l-caps");
    assert!((measure(&closed).unwrap().volume-12.).abs()<T);
    let extension=create_box(BodyId("extension".into()),RigidPlacement::try_from(Plane{origin:Vec3::new(4.,0.,0.),..Plane::xy()}).unwrap(),1.,1.,2.).unwrap();
    let mut s=KernelSessionV2::new("cap-then-boolean").unwrap();
    for b in [&closed,&extension]{s.execute(KernelCommandV2::ImportBrep{archive:serde_json::to_string(b).unwrap()}).unwrap();}
    s.execute(serde_json::from_value(json!({"type":"boolean","operation":"union","left":"l-wall","right":"extension"})).unwrap()).unwrap();
    assert_eq!(s.entities().count(),1);
    assert!((measure(s.body(&EntityIdV2("l-wall".into())).unwrap()).unwrap().volume-14.).abs()<T*100.);
}
#[test]
fn capped_decimal_box_can_continue_with_native_chamfer(){
    let open=rectangular(false);
    let closed=close(&open,"box-caps");
    let rail=closed.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end}
        if (start.z-end.z).abs()>1.&& (start.x-end.x).abs()<T&&(start.y-end.y).abs()<T)).unwrap();
    let out=crate::brep::v2::fillet::edge_chamfer::chamfer_edge(&closed,&rail.id,0.2,FaceId("chamfer-after-cap".into()),T).unwrap().body;
    validate::validate(&out,T).unwrap();
    assert!((measure(&out).unwrap().volume-23.96).abs()<T*100.);
}
#[test]
fn rational_degree_one_sheet_with_geometrically_closed_seam_caps_as_native_planes(){
    use crate::{ControlPoint,NurbsCurve};
    let p=[Vec3::zero(),Vec3::new(4.,0.,0.),Vec3::new(4.,3.,0.),Vec3::new(0.,3.,0.),Vec3::zero()];
    let c=NurbsCurve::new(1,vec![0.,0.,1.,2.,3.,4.,4.],p.iter().enumerate().map(|(i,p)|ControlPoint::new(*p,1.+(i%2) as f64)).collect(),false).unwrap();
    let old=crate::brep::v2::sweep_extrude::sweep_curve_wall(BodyId("old-line-wall".into()),&c,Vec3::new(0.,0.,2.),T).unwrap();
    let solid=cap_all_planar_openings(&old,"cap-line",T).unwrap().body;
    assert!(solid.faces.iter().all(|f|matches!(f.surface,Surface3D::Plane{..})));
    assert_eq!(old.vertices,solid.vertices);
    assert!((measure(&solid).unwrap().volume-24.).abs()<T*100.);
}

#[test]
fn rotated_thirty_degree_skew_stock_caps_at_its_original_native_placement(){
    let b=rectangular(true);
    let rotated=crate::brep::v2::transform::rotate_body(&b,Vec3::zero(),Vec3::new(1.,1.,1.),std::f64::consts::PI/6.,T).unwrap().body;
    let capped=close(&rotated,"rotated-skew");
    assert_eq!(capped.placement,rotated.placement);
    assert!((measure(&capped).unwrap().volume-24.).abs()<T*100.);
}
#[test]
fn zero_volume_planar_sheet_is_not_a_solid_no_matter_which_orientation_is_tried(){
    let p=[[0.,0.],[2.,0.],[2.,1.],[0.,1.]];
    let profile=PlanarProfile{frame:Plane::xy(),outer:(0..4).map(|i|Line{start:p[i],end:p[(i+1)%4]}).collect(),holes:vec![]};
    let sheet=crate::brep::v2::sweep_extrude::create_planar_srf(BodyId("flat-sheet".into()),&profile,T).unwrap();
    assert!(cap_all_planar_openings(&sheet,"invalid",T).is_err());
}

#[test]
fn archived_rational_circle_and_line_walls_cap_at_decimal_sheared_translation() {
    use crate::{ControlPoint,NurbsCurve};
    let d=Vec3::new(0.3,0.7,2.);
    let frame=Plane{origin:Vec3::new(0.15,0.23,0.),..Plane::xy()};
    let circle=NurbsCurve::circle(frame,1.);
    let p=[Vec3::new(0.15,0.23,0.),Vec3::new(4.15,0.23,0.),Vec3::new(4.15,3.23,0.),Vec3::new(0.15,3.23,0.),Vec3::new(0.15,0.23,0.)];
    let polyline=NurbsCurve::new(1,vec![0.,0.,1.,2.,3.,4.,4.],p.iter().enumerate().map(|(i,p)|ControlPoint::new(*p,1.+(i%2) as f64)).collect(),false).unwrap();
    for (curve,volume) in [(circle,2.*std::f64::consts::PI),(polyline,24.)] {
        let open=crate::brep::v2::sweep_extrude::sweep_curve_wall(BodyId("archived-rational-wall".into()),&curve,d,T).unwrap();
        let capped=cap_all_planar_openings(&open,"common-displacement-caps",T).unwrap().body;
        assert_eq!(capped.vertices,open.vertices);
        assert!(capped.coedges.iter().all(|c|c.twin.is_some()));
        validate::validate(&capped,T).unwrap();
        assert!((measure(&capped).unwrap().volume-volume).abs()<1e-7);
    }
}
