//! Native corresponding-corner closed solid loft: no mesh-derived geometry.
use std::collections::{BTreeMap,BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,ShellKind,Surface3D,
    ruled_tower::create_from_rings,measure::volume_centroid,tessellate::tessellate,validate::validate};
const T:f64=1e-9;
fn p(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn rings()->Vec<Vec<Vec3>>{
    let ring=|xy:&[[f64;2]],z:f64,angle:f64,offset:[f64;2]| {
        let (s,c)=angle.sin_cos();
        xy.iter().map(|[x,y]|p(x*c-y*s+offset[0],x*s+y*c+offset[1],z)).collect()
    };
    vec![
      ring(&[[-3.,-2.],[3.,-2.],[3.,2.],[-3.,2.]],0.,0.,[0.,0.]),
      ring(&[[-2.,-1.5],[2.,-1.5],[1.6,1.7],[-1.8,1.5]],3.,0.25,[0.15,-0.23]),
      ring(&[[-2.5,-1.],[2.5,-1.],[2.2,1.3],[-2.3,1.1]],8.,0.05,[-0.25,0.7]),
    ]
}
fn area_centroid(r:&[Vec3])->(f64,Vec3){
    let mut twice=0.;let mut weighted=Vec3::zero();
    for (a,b) in r.iter().zip(r.iter().cycle().skip(1)){
        let cross=a.x*b.y-b.x*a.y;twice+=cross;weighted=weighted+(*a+*b)*cross;
    }
    (twice/2., p(weighted.x/(3.*twice),weighted.y/(3.*twice),r[0].z))
}
// Independent integration: affine interpolation in each band yields
// quadratic area and cubic first moments; Simpson exactly integrates both.
fn independent(rings:&[Vec<Vec3>])->(f64,Vec3){
    let mut v=0.;let mut m=Vec3::zero();
    for pair in rings.windows(2){
        let dz=pair[1][0].z-pair[0][0].z;
        for (t,w) in [(0.,1.),(0.5,4.),(1.,1.)]{
            let slice=pair[0].iter().zip(&pair[1]).map(|(a,b)|*a*(1.-t)+*b*t).collect::<Vec<_>>();
            let (area,c)=area_centroid(&slice);let volume=area*dz*w/6.;
            v+=volume;m=m+c*volume;
        }
    }
    (v,m*(1./v))
}
fn verify(map:impl Fn(Vec3)->Vec3,descending:bool){
    let local=rings();let (expected,centroid)=independent(&local);
    let mut world=local.iter().map(|r|r.iter().map(|&q|map(q)).collect()).collect::<Vec<Vec<_>>>();
    if descending{world.reverse();}
    let b=create_from_rings(BodyId("loft".into()),&world,T).unwrap();
    validate(&b,T).unwrap();
    assert_eq!(b.shells.len(),1);
    assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(12,20,10));
    assert!(b.coedges.iter().all(|c|c.twin.is_some()));
    assert_eq!(b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    for f in b.faces.iter().take(8){
        let Surface3D::NurbsSurface{surface}=&f.surface else{panic!("native ruled face")};
        assert_eq!((surface.degree_u,surface.degree_v,surface.num_u,surface.num_v),(1,1,2,2));
    }
    for q in world.iter().flatten(){
        assert!(b.vertices.iter().any(|v|b.placement.world_point(v.position).unwrap().distance(*q)<T),"{q:?}");
    }
    let mass=volume_centroid(&b,T).unwrap();
    assert!((mass.volume-expected).abs()<1e-8,"{} != {expected}",mass.volume);
    assert!(mass.centroid.distance(map(centroid))<1e-8);
    let d=tessellate(&b,0.001).unwrap();
    assert_eq!(d.triangle_face_ids.iter().collect::<BTreeSet<_>>().len(),10);
    assert_eq!(d.edge_segment_ids.iter().collect::<BTreeSet<_>>().len(),20);
    let bits=|i:u32|d.mesh.positions[i as usize].map(|v|if v==0.{0}else{v.to_bits()});
    let mut edges=BTreeMap::new();
    for tri in d.mesh.indices.chunks_exact(3){
        for i in 0..3{
            let(a,b)=(bits(tri[i]),bits(tri[(i+1)%3]));
            let (key,sign)=if a<b{((a,b),1)}else{((b,a),-1)};
            let counts=edges.entry(key).or_insert((0,0));counts.0+=1;counts.1+=sign;
        }
    }
    assert!(edges.values().all(|x|*x==(2,0)),"packed display must be watertight and oriented");
}
#[test]fn dissimilar_twisted_sections_have_closed_native_bands_and_exact_volume(){verify(|p|p,false)}
#[test]fn inclined_translated_common_axis_keeps_world_corners_and_centroid(){verify(|q|p(10.+q.x,20.+0.6*q.y-0.8*q.z,0.15+0.8*q.y+0.6*q.z),false)}
#[test]fn descending_station_order_is_same_geometric_volume(){verify(|q|q,true)}
#[test]fn rejected_only_invalid_or_nonparallel_unproved_rings(){
    let mut rs=rings();rs[1].reverse();
    assert!(create_from_rings(BodyId("cross".into()),&rs,T).is_err());
    let mut rs=rings();rs[1][0].z+=0.1;
    assert!(create_from_rings(BodyId("nonparallel".into()),&rs,T).is_err());
    let mut rs=rings();rs[1][0]=rs[1][1];
    assert!(create_from_rings(BodyId("collapsed".into()),&rs,T).is_err());
}

#[test]
fn independent_architecture_qa_rectangle_trapezoid_rotated_rectangle(){
    // Independently supplied by the architectural QA lane. Areas 24,12,6,
    // band Simpson volumes 53 and 25.794228634059948 m³.
    let (sin,cos)=30f64.to_radians().sin_cos();
    let r=vec![
        vec![p(0.,0.,0.),p(6.,0.,0.),p(6.,4.,0.),p(0.,4.,0.)],
        vec![p(0.5,0.5,3.),p(5.5,0.5,3.),p(4.5,3.5,3.),p(1.5,3.5,3.)],
        [(-1.,-1.5),(1.,-1.5),(1.,1.5),(-1.,1.5)].map(|(x,y)|
            p(3.+cos*x-sin*y,2.+sin*x+cos*y,6.)).to_vec(),
    ];
    let (volume,center)=independent(&r);
    assert!((volume-78.79422863405995).abs()<1e-8,"{volume}");
    let body=create_from_rings(BodyId("independent-qa".into()),&r,T).unwrap();
    let measured=volume_centroid(&body,T).unwrap();
    assert!((measured.volume-volume).abs()<1e-8);
    assert!(measured.centroid.distance(center)<1e-8);
    assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(12,20,10));
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    for &q in r.iter().flatten(){assert!(body.vertices.iter().any(|v|body.placement.world_point(v.position).unwrap().distance(q)<T));}
}
