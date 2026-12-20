use super::*;

#[test]
fn waveb_curved_closed_cap_u_axis_and_coupled_reparameterization_rejection() {
    use crate::brep::v2::{measure::volume_centroid, sweep_extrude::create_heightfield_solid};
    let points=(0..3).flat_map(|i|(0..3).map(move|j| ControlPoint::new(Vec3::new(6.*i as f64,4.*j as f64,3.+j as f64+(i==1 && j==1) as u8 as f64),1.))).collect();
    let k=vec![0.,0.,0.,1.,1.,1.];
    let tensor=NurbsSurface::new(2,2,k.clone(),k,3,3,points).unwrap();
    let stock=create_heightfield_solid(id("transpose"),Plane::xy(),12.,8.,&tensor,TOL).unwrap();
    let support=Plane{origin:Vec3::new(6.,0.,0.),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_z(),normal:Vec3::unit_x()};
    let uv=[[0.,0.],[8.,0.],[8.,8.],[0.,8.]];
    let profile=PlanarProfile{frame:support,outer:(0..4).map(|i|ProfileSegment::Line{start:uv[i],end:uv[(i+1)%4]}).collect(),holes:vec![]};
    let cutter=create_planar_srf(id("vertical-x"),&profile,TOL).unwrap();
    let r=cut_closed(&stock,&cutter).unwrap().unwrap();
    assert_eq!(r.section.axis,IsoAxis::U);
    for (i,b) in r.bodies.iter().enumerate() {
        assert!((volume_centroid(b,TOL).unwrap().volume-592./3.).abs()<1e-10);
        let cm=volume_centroid(b,TOL).unwrap().centroid;
        assert!(cm.distance(Vec3::new(if i==0{447./148.}else{1329./148.},160./37.,3879./1850.))<1e-10);
        // Move BOTH model spline and cap pcurve identically by a unit in
        // the last place: endpoints and exact plane lift still agree. Only
        // binding the full owned roof isocurve can reject this forgery.
        let mut forged=b.clone();
        for co in &mut forged.coedges {if let PCurve2D::NurbsCurve{control_points:p,..}=&mut co.pcurve{p[1].position[1]=p[1].position[1].next_up();}}
        for e in &mut forged.edges {if let Curve3D::NurbsCurve{curve}=&mut e.curve {curve.control_points[1].pos.z=curve.control_points[1].pos.z.next_up();}}
        assert!(validate(&forged,TOL).is_err());assert!(write_step(&forged,StepSchema::Ap242).is_err());
        let mut forged=b.clone();
        let eid=forged.edges.iter().find(|e|matches!(e.curve,Curve3D::NurbsCurve{..})).unwrap().id.clone();
        for co in &mut forged.coedges {if co.edge==eid {co.twin=None;}}
        assert!(validate(&forged,TOL).is_err());
        for schema in [StepSchema::Ap214,StepSchema::Ap242]{assert_eq!(read_step(&write_step(b,schema).unwrap()).unwrap(),*b);}
    }
}
