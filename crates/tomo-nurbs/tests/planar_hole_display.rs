use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    tessellate::{tessellate, BodyDisplay},
    transform::{rotate_body, scale_3d},
    validate::validate,
    BodyId, BrepBodyV2, FaceId, ShellKind,
};

const TOL: f64 = 1e-9;
fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(&start,&end)| ProfileSegment::Line {start,end}).collect()
}

fn profile(two_holes: bool) -> PlanarProfile {
    let mut holes=vec![ring(&[[0.7,3.1],[1.51,3.698],[7.99,3.75],[8.8,3.1]])];
    if two_holes {holes.push(ring(&[[2.1,6.1],[2.51,6.698],[5.79,6.75],[6.2,6.22]]));}
    PlanarProfile {
        frame: Plane::xy(),
        outer:ring(&[[0.,0.],[10.,0.],[10.,8.],[0.,10.]]),
        holes,
    }
}
fn make(profile:&PlanarProfile)->BrepBodyV2 {
    create_extrude_profile(BodyId("panel".into()),profile,Vec3::new(0.,0.,-0.25),TOL).unwrap()
}

fn display_has_material(display:&BodyDisplay,cap:&FaceId,point:[f64;2])->bool{
    let cross=|a:[f64;2],b:[f64;2],p:[f64;2]| (b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]);
    display.mesh.indices.chunks_exact(3).zip(&display.triangle_face_ids).any(|(t,id)|{
        if id!=cap{return false;}
        let [a,b,c]=[t[0],t[1],t[2]].map(|i|{
            let p=display.mesh.positions[i as usize];[p[0] as f64,p[1] as f64]
        });
        let signs=[cross(a,b,point),cross(b,c,point),cross(c,a,point)];
        signs.iter().all(|v|*v>=-1e-8)||signs.iter().all(|v|*v<=1e-8)
    })
}

fn assert_display(body:&BrepBodyV2,scale:f64,holes:usize){
    validate(body,TOL).unwrap();
    let before=serde_json::to_vec(body).unwrap();
    let mass=measure(body).unwrap();
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    for tol in [0.001,0.01,0.1] {
        let display=tessellate(body,tol).unwrap();
        assert_eq!(display.placement,body.placement);
        assert_eq!(display.mesh.indices.len(),display.triangle_face_ids.len()*3);
        assert_eq!(display.mesh.edges.len(),display.edge_segment_ids.len()*2);
        assert_eq!(display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),body.faces.iter().map(|f|&f.id).collect());
        assert_eq!(display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),body.edges.iter().map(|e|&e.id).collect());
        let cap_faces=body.faces.iter().filter(|f|f.inner_loops.len()==holes).collect::<Vec<_>>();
        assert_eq!(cap_faces.len(),2);
        for f in cap_faces {
            assert_eq!(display.triangle_face_ids.iter().filter(|id|**id==f.id).count(),2+6*holes);
            for p in [[3.,3.4],[3.,6.4],[8.4,1.4]].into_iter().take(holes) {
                assert!(!display_has_material(&display,&f.id,[p[0]*scale,p[1]*scale]),"triangle filled a true opening");
            }
            for p in [[1.,1.],[9.,6.],[3.,4.5]] {
                assert!(display_has_material(&display,&f.id,[p[0]*scale,p[1]*scale]),"missing valid panel material");
            }
        }
        let reopened=decode_v2_json(std::str::from_utf8(&before).unwrap()).unwrap();
        let other=tessellate(&reopened,tol).unwrap();
        assert_eq!(display.mesh.positions,other.mesh.positions);
        assert_eq!(display.mesh.indices,other.mesh.indices);
        assert_eq!(display.triangle_face_ids,other.triangle_face_ids);
        assert_eq!(display.edge_segment_ids,other.edge_segment_ids);
    }
    assert_eq!(serde_json::to_vec(body).unwrap(),before);
    assert_eq!(measure(body).unwrap(),mass);
}

#[test]
fn two_disjoint_holes_share_a_bridge_vertex_without_losing_native_display(){
    let b=make(&profile(true));
    assert_display(&b,1.,2);
    let rot=rotate_body(&b,Vec3::zero(),Vec3::new(1.,0.,0.),0.61,TOL).unwrap().body;
    assert_display(&rot,1.,2);
    let scale=scale_3d(&b,Vec3::zero(),Vec3::new(2.,2.,2.),TOL).unwrap().body;
    assert_display(&scale,2.,2);
}

#[test]
fn valid_one_hole_and_invalid_touching_holes_retain_existing_boundaries(){
    assert_display(&make(&profile(false)),1.,1);
    let mut invalid=profile(true);
    invalid.holes[1]=ring(&[[2.,3.4],[3.,3.4],[3.,6.5],[2.,6.5]]);
    assert!(create_extrude_profile(BodyId("invalid".into()),&invalid,Vec3::new(0.,0.,-0.25),TOL).is_err());
}
#[test]
fn reordered_and_three_hole_regions_keep_every_pick_and_opening(){
    let mut p=profile(true);
    p.holes.reverse();
    assert_display(&make(&p),1.,2);
    p.holes.push(ring(&[[8.,1.],[8.,1.8],[8.8,1.8],[8.8,1.]]));
    assert_display(&make(&p),1.,3);
}