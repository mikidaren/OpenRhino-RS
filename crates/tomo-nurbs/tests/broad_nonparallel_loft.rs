use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BodyId, ShellKind, Surface3D, measure::volume_centroid,
    ruled_tower::create_from_rings, tessellate::tessellate, validate::validate,
};
fn p(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn ring(i:usize)->Vec<Vec3>{
    let sign=if i%2==0{1.}else{-1.};let i=i as f64;
    let o=p(0.15+0.2*i,0.23+0.1*sign,3.*i);
    let u=p(6.-0.2*i,0.1*i,0.15*i);
    let v=p(-0.05*i,4.+0.05*i,0.15*sign);
    vec![o,o+u,o+u*(1.+0.18*sign)+v*(1.-0.24*sign),o+v]
}
fn verify(n:usize,expected:f64,shift:Vec3){
    let rings=(0..n).map(|i|ring(i).into_iter().map(|p|p+shift).collect()).collect::<Vec<Vec<_>>>();
    let body=create_from_rings(BodyId("broad-non-affine".into()),&rings,1e-9)
        .unwrap_or_else(|e|panic!("{n} real tilted trapezoidal stations: {e}"));
    validate(&body,1e-9).unwrap();
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    assert_eq!(body.vertices.len(),4*n);
    assert_eq!(body.faces.len(),4*(n-1)+2);
    assert!(body.coedges.iter().all(|e|e.twin.is_some()));
    assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    for &x in rings.iter().flatten(){
        assert!(body.vertices.iter().any(|v|body.placement.world_point(v.position).unwrap().distance(x)<1e-9));
    }
    assert_eq!(tessellate(&body,0.001).unwrap().triangle_face_ids.iter().collect::<std::collections::BTreeSet<_>>().len(),body.faces.len());
    let m=volume_centroid(&body,1e-9).unwrap();
    assert!((m.volume-expected).abs()<1e-8,"{} != {expected}",m.volume);
}
#[test]
fn independently_tilted_large_non_affine_changes_and_long_loft_are_not_resampled(){
    // Values come from an independent exact rational divergence-theorem
    // integration on authored bilinear skin + cap triangles.
    verify(3,144.3305652,Vec3::zero());
    verify(6,345.2183484,p(13.15,-8.23,4.5));
}
