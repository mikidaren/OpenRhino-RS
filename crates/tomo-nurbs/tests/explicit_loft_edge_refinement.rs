use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BodyId, ShellKind, Surface3D, measure::volume_centroid,
    ruled_tower::{create_from_edge_subdivisions,create_from_rings,LoftEdgeSplit},
    session::KernelSessionV2, command::EntityIdV2, tessellate::tessellate,
};
fn r(coords:&[[i32;2]],z:f64)->Vec<Vec3>{coords.iter().map(|p|Vec3::new(p[0] as f64,p[1] as f64,z)).collect()}
fn split(edge:usize)->LoftEdgeSplit {LoftEdgeSplit{edge,numerator:1,denominator:2}}
fn verify(name:&str,rings:Vec<Vec<Vec3>>,splits:Vec<Vec<LoftEdgeSplit>>,corner:Vec3,expected:f64){
    let id=BodyId(name.into());
    assert!(create_from_rings(id.clone(),&rings,1e-9).is_err(),"no implicit fitting or silent split");
    let body=create_from_edge_subdivisions(id,&rings,&splits,1e-9).unwrap();
    let n=rings[0].len()+splits[0].len();
    assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(2*n,3*n,n+2));
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    assert!(body.coedges.iter().all(|e|e.twin.is_some()));
    for &q in rings.iter().flatten().chain(std::iter::once(&corner)){
        assert!(body.vertices.iter().any(|v|body.placement.world_point(v.position).unwrap().distance(q)<1e-9),"{q:?}");
    }
    assert!((volume_centroid(&body,1e-9).unwrap().volume-expected).abs()<1e-9);
    let d=tessellate(&body,0.002).unwrap();
    let pt=|i:u32|{let [x,y,z]=d.mesh.positions[i as usize];Vec3::new(x as f64,y as f64,z as f64)};
    assert!(d.mesh.indices.chunks_exact(3).all(|t|(pt(t[1])-pt(t[0])).cross(pt(t[2])-pt(t[0])).length()>0.));
    let mut doc=KernelSessionV2::new(name).unwrap();
    doc.import_bodies_atomic_at(0,vec![body.clone()]).unwrap();
    let checkpoint=doc.export_checkpoint_json().unwrap();
    let reopened=KernelSessionV2::import_checkpoint_json("cold",&checkpoint).unwrap();
    assert_eq!(reopened.body(&EntityIdV2(name.into())).unwrap(),&body);
}
#[test]
fn triangle_to_rectangle_preserves_hypotenuse_and_all_authored_vertices(){
    // The added vertex lies exactly at the hypotenuse midpoint, without
    // moving the adjacent ring edges. Linear sectional area 12→24 times h=6.
    verify("triangle-rectangle",vec![r(&[[0,0],[6,0],[0,4]],0.),r(&[[0,0],[6,0],[6,4],[0,4]],6.)],
        vec![vec![split(1)],vec![]],Vec3::new(3.,2.,0.),108.);
}
#[test]
fn pentagon_to_rectangle_preserves_explicit_straight_edge_reparameterization(){
    // The top ring still has precisely the 6×4 rectangular outline.
    verify("pentagon-rectangle",vec![r(&[[0,0],[6,0],[7,2],[5,4],[0,4]],0.),r(&[[0,0],[6,0],[6,4],[0,4]],5.)],
        vec![vec![],vec![split(1)]],Vec3::new(6.,2.,5.),122.5);
}
#[test]
fn split_incident_to_seam_keeps_native_cap_and_nonzero_display_triangles() {
    let rings=vec![r(&[[0,0],[6,0],[0,4]],0.),r(&[[0,0],[6,0],[6,4],[0,4]],6.)];
    let averaged=102.; // area endpoints 12/24 and midpoint 16.5; Simpson in z
    verify("seam-adjacent-split",rings,vec![vec![split(0)],vec![]],Vec3::new(3.,0.,0.),averaged);
}
#[test]
fn invalid_split_and_backtracking_profile_remain_rejected(){
    let tri=r(&[[0,0],[6,0],[0,4]],0.);
    let quad=r(&[[0,0],[6,0],[6,4],[0,4]],6.);
    let bad=LoftEdgeSplit{edge:1,numerator:2,denominator:2};
    assert!(create_from_edge_subdivisions(BodyId("over-edge".into()),&[tri.clone(),quad.clone()],&[vec![bad],vec![]],1e-9).is_err());
    let backtrack=r(&[[0,0],[6,0],[3,0],[0,4]],6.);
    assert!(create_from_edge_subdivisions(BodyId("backtrack".into()),&[tri,backtrack],&[vec![split(1)],vec![]],1e-9).is_err());
}
