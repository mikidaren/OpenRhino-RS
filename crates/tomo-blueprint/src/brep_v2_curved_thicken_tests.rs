use super::*;
use tomo_nurbs::brep::v2::{Curve3D, measure::measure, tessellate::tessellate};

#[test]
fn actual_strict_import_fixture_thickens_both_normal_directions_and_keeps_source_rims() {
    let source:BrepBodyV2=serde_json::from_str(include_str!("brep_v2_curved_thicken_fixture.json")).unwrap();
    assert_both_signed_sectors(source);
}
#[test]
fn actual_graph_baked_native_revolve_meridian_thickens_without_sampling(){
    let source:BrepBodyV2=serde_json::from_str(include_str!("brep_v2_revolved_axial_fixture.json")).unwrap();
    assert!(matches!(source.faces[0].surface,Surface3D::RevolvedSurface{..}));
    assert_both_signed_sectors(source);
}
fn assert_both_signed_sectors(source:BrepBodyV2){
    let original=source.clone();
    let radius:f64=5.;let height:f64=3.;let angle=std::f64::consts::FRAC_PI_2;
    for thickness in [0.2,-0.2] {
        let result=thicken_finite_cylinder(&source,BodyId(format!("sector:{thickness}")),thickness).unwrap();
        assert_eq!(source,original);assert_eq!(result.placement,source.placement);
        assert_eq!(result.shells[0].kind,ShellKind::Outer);
        assert_eq!((result.faces.len(),result.vertices.len(),result.edges.len(),result.coedges.len()),(6,8,12,24));
        for coedge in &result.coedges {
            let twin=result.coedges.iter().find(|c|Some(&c.id)==coedge.twin.as_ref()).expect("closed twin");
            assert_eq!(twin.twin.as_ref(),Some(&coedge.id));assert_eq!(twin.edge,coedge.edge);assert_ne!(twin.orientation,coedge.orientation);
        }
        let mut radii=result.faces.iter().filter_map(|f|match &f.surface{
            Surface3D::ExtrudedSurface{profile:Curve3D::Arc{radius,..},..}=>Some(*radius),_=>None
        }).collect::<Vec<_>>();
        radii.sort_by(f64::total_cmp); let shifted: f64=radius-thickness;
        assert_eq!(radii,[radius.min(shifted),radius.max(shifted)]);
        assert_eq!(result.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),4);
        for v in &source.vertices {assert!(result.vertices.iter().any(|x|x.position.distance(v.position)<1e-8));}
        let expected:f64=height*angle*0.5*(radius*radius-shifted*shifted).abs();
        assert!((measure(&result).unwrap().volume-expected).abs()<1e-8);
        let display=tessellate(&result,0.001).unwrap();
        assert_eq!(display.placement,result.placement);assert!(!display.mesh.indices.is_empty());
        assert_eq!(display.triangle_face_ids.len()*3,display.mesh.indices.len());
        assert_eq!(display.edge_segment_ids.len()*2,display.mesh.edges.len());
    }
}
