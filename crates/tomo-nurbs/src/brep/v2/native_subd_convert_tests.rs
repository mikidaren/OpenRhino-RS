use super::*;
use crate::brep::v2::{
    control_edit_types::{ControlEditActionV2,ControlPointEditV2,ControlEditV2,ControlTargetV2},
    command::{KernelCommandV2,EntityIdV2},
    native_subd::from_cage,
    native_surface_controls::edit_surface,
    session::KernelSessionV2,SubdDisplayModeV2,Surface3D,
};
use tomo_geom::Plane;

fn grid()->SubDMesh{
    let mut vertices=Vec::new();let mut faces=Vec::new();
    let (sin,cos)=0.37_f64.sin_cos();
    for u in 0..4 {for v in 0..4{
        let x=u as f64*0.73;let y=v as f64*0.91;
        vertices.push(Vec3::new(0.15+x*cos-y*sin,0.23+x*sin+y*cos,0.12+0.09*x*y+0.07*x*x));
        if u<3&&v<3 {faces.push(vec![4*u+v,4*(u+1)+v,4*(u+1)+v+1,4*u+v+1]);}
    }}
    SubDMesh{name:"decimal tilted regular cage".into(),vertices,faces,creases:Default::default(),reflect_plane:None}
}
fn cube()->SubDMesh{
    let p=[[-1.,-1.,-1.],[1.,-1.,-1.],[1.,1.,-1.],[-1.,1.,-1.],[-1.,-1.,1.],[1.,-1.,1.],[1.,1.,1.],[-1.,1.,1.]];
    SubDMesh{name:"extraordinary cube".into(),vertices:p.map(|p|Vec3::new(p[0]+0.15,p[1]+0.23,p[2]+0.3)).to_vec(),
        faces:vec![vec![0,3,2,1],vec![4,5,6,7],vec![0,1,5,4],vec![1,2,6,5],vec![2,3,7,6],vec![3,0,4,7]],
        creases:Default::default(),reflect_plane:None}
}
fn native(cage:&SubDMesh,id:&str)->BrepBodyV2{
    let placement=RigidPlacement::try_from(Plane::from_origin_normal(Vec3::new(0.25,0.17,1.2),Vec3::new(0.,0.6,0.8))).unwrap();
    from_cage(BodyId(id.into()),placement,cage,SubdDisplayModeV2::Smooth).unwrap()
}
fn surface(body:&BrepBodyV2)->&NurbsSurface{
    let Surface3D::NurbsSurface{surface}= &body.faces[0].surface else {panic!("native NURBS output required")};
    surface
}
fn assert_natural(body:&BrepBodyV2){
    assert_eq!(body.faces.len(),1);assert_eq!(body.vertices.len(),4);assert_eq!(body.edges.len(),4);assert_eq!(body.coedges.len(),4);
    assert_eq!(body.shells[0].kind,ShellKind::Open);
    let s=surface(body);
    for i in 0..=16{
        let t=i as f64/16.;
        let expected=[s.evaluate(t,0.),s.evaluate(1.,t),s.evaluate(t,1.),s.evaluate(0.,t)];
        for (edge,e) in body.edges.iter().zip(expected) {
            let super::super::Curve3D::NurbsCurve{curve}= &edge.curve else {panic!("native boundary required")};
            assert!((curve.evaluate(t)-e).length()<1e-9);
        }
    }
    validate::validate(body,1e-9).unwrap();
}

#[test]
fn regular_decimal_rotated_span_is_real_bicubic_and_preserves_source_geometry(){
    let cage=grid();let native=native(&cage,"cage");
    let out=extract_face_with_quality(&native,&native.faces[4].id,"extract",1e-9).unwrap();
    assert_eq!(out.bodies.len(),1);assert_eq!(out.bodies[0].id.0,"extract_1");
    assert_eq!(out.quality.exact_regular_faces,1);assert_eq!(out.quality.approximated_source_faces,0);
    assert!(out.quality.approximation_upper_m.is_none());assert!(out.quality.tolerance_reached);
    let actual=surface(&out.bodies[0]);assert_eq!((actual.degree_u,actual.degree_v),(3,3));
    let patch=regular_limit_patch(&cage,4).unwrap();
    let reference=NurbsSurface::new(3,3,patch.knots_u.to_vec(),patch.knots_v.to_vec(),4,4,
        patch.controls.into_iter().flatten().map(ControlPoint::unweighted).collect()).unwrap();
    for u in 0..=20{for v in 0..=20{
        let (u,v)=(u as f64/20.,v as f64/20.);
        assert!((actual.evaluate(u,v)-reference.evaluate(u,v)).length()<2e-12);
    }}
    assert_eq!(out.bodies[0].placement,native.placement);
    assert_natural(&out.bodies[0]);
}

#[test]
fn extracted_surface_has_independent_editable_points_and_cold_history(){
    let cage=grid();let original=native(&cage,"source");
    let extracted=extract_face(&original,&original.faces[4].id,"subd_face",1e-9).unwrap().remove(0);
    let old=surface(&extracted).control_points[5].pos;
    let new=extracted.placement.world_point(old+Vec3::new(0.1,-0.2,0.3)).unwrap();
    let moved=edit_surface(&extracted,&extracted.faces[0].id,&ControlEditActionV2::Move{
        points:vec![ControlPointEditV2{index:5,point:new}],edit_points:false,
    }).unwrap();
    assert!((surface(&moved).control_points[5].pos-old).length()>0.3);
    assert_natural(&moved);
    let original_cage=to_cage(&original).unwrap();
    assert_eq!(original_cage.vertices,cage.vertices);assert_eq!(original_cage.faces,cage.faces);
    let mut s=KernelSessionV2::new("subd-extraction-test").unwrap();
    let id=EntityIdV2(extracted.id.0.clone());
    let target=ControlTargetV2{entity:id.clone(),face:Some(extracted.faces[0].id.clone())};
    s.import_bodies_atomic_at(0,vec![original,extracted.clone()]).unwrap();
    s.execute(KernelCommandV2::ControlEdit{edits:vec![ControlEditV2{target:target.clone(),action:ControlEditActionV2::Move{
        points:vec![ControlPointEditV2{index:5,point:new}],edit_points:false,
    }}]}).unwrap();
    assert_eq!(s.body(&id).unwrap(),&moved);
    s.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(s.body(&id).unwrap(),&extracted);
    s.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(s.body(&id).unwrap(),&moved);
    let q=surface(&moved).evaluate(1./3.,1./3.)+Vec3::new(0.05,0.02,-0.01);
    let world=moved.placement.world_point(q).unwrap();
    s.execute(KernelCommandV2::ControlEdit{edits:vec![ControlEditV2{target,action:ControlEditActionV2::Move{
        points:vec![ControlPointEditV2{index:5,point:world}],edit_points:true,
    }}]}).unwrap();
    assert!((surface(s.body(&id).unwrap()).evaluate(1./3.,1./3.)-q).length()<1e-9);
    let checkpoint=s.export_checkpoint_json().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("cold-subd-extraction",&checkpoint).unwrap();
    assert_eq!(cold.revision(),s.revision());
    assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
}

#[test]
fn extraordinary_cube_full_conversion_has_bounded_coverage_and_no_fake_solid(){
    let cage=cube();let source=native(&cage,"extraordinary");
    let out=convert_all_with_quality(&source,"converted",0.001).unwrap();
    assert_eq!(out.quality.source_faces,6);assert_eq!(out.quality.exact_regular_faces,0);assert_eq!(out.quality.exact_sharp_planar_faces,0);assert_eq!(out.quality.exact_sharp_bilinear_faces,0);
    assert_eq!(out.quality.approximated_source_faces,6);assert!(!out.quality.tolerance_reached);
    let bound=out.quality.approximation_upper_m.unwrap();assert!(bound>0.001&&bound<3.6);
    assert_eq!(out.bodies.len(),96);
    for (i,covered) in out.quality.coverage.iter().enumerate() {
        assert_eq!(covered.source_face,i);assert_eq!(covered.output_ids.len(),16);assert_eq!(covered.refinement_level,2);
        assert!(!covered.regular_exact_span);
    }
    assert!(out.bodies.iter().any(|b|surface(b).degree_u==3));
    assert!(out.bodies.iter().any(|b|surface(b).degree_u==1));
    for b in &out.bodies {assert_natural(b);}
    let unique=out.bodies.iter().map(|b|b.id.0.clone()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(),96);
}

#[test]
fn a_boundary_cage_is_approximated_with_explicit_conservative_bound(){
    let cage=SubDMesh{name:"open twisted face".into(),vertices:vec![Vec3::new(0.1,0.2,0.3),Vec3::new(2.1,0.2,0.4),Vec3::new(2.1,1.2,0.9),Vec3::new(0.1,1.2,0.5)],
        faces:vec![vec![0,1,2,3]],creases:Default::default(),reflect_plane:None};
    let source=native(&cage,"boundary");
    let out=extract_face_with_quality(&source,&source.faces[0].id,"boundary_patch",1e-3).unwrap();
    assert_eq!(out.quality.source_faces,1);assert_eq!(out.quality.approximated_source_faces,1);
    assert!(!out.quality.tolerance_reached);assert!(out.quality.approximation_upper_m.unwrap()>0.0);
    assert_eq!(out.quality.coverage[0].output_ids.len(),out.bodies.len());
    assert!(out.bodies.len()>=4);
    for b in &out.bodies {assert_natural(b);}
}

#[test]
fn full_mixed_cage_preserves_every_source_including_exact_regular_centre(){
    let source=native(&grid(),"mixed");
    let out=convert_all(&source,"mixed_result",0.1).unwrap();
    assert_eq!(out[0].id.0,"mixed_result_1");
    assert!(out.len()>=9);assert!(out.iter().all(|b|b.faces.len()==1));
}

#[test]
fn invalid_tolerance_or_stale_face_never_produces_output(){
    let source=native(&grid(),"bad_request");
    assert!(extract_face(&source,&FaceId("missing".into()),"bad",1e-3).is_err());
    assert!(convert_all(&source,"bad",f64::NAN).is_err());
}

#[test]
fn fully_creased_decimal_box_is_six_exact_editable_planar_panels(){
    let cage=tomo_subd::native_box(2.15,3.23,4.17,1,1,1).unwrap();
    let source=native(&cage,"sharp_box");
    let out=convert_all_with_quality(&source,"sharp_panel",1e-9).unwrap();
    assert_eq!(out.bodies.len(),6);
    assert_eq!(out.quality.exact_sharp_planar_faces,6);
    assert_eq!(out.quality.approximated_source_faces,0);
    assert_eq!(out.quality.approximation_upper_m,None);
    assert!(out.quality.tolerance_reached);
    for (i,b) in out.bodies.iter().enumerate(){
        assert_eq!(surface(b).degree_u,1);
        assert!(out.quality.coverage[i].sharp_planar_exact);
        assert_eq!(out.quality.coverage[i].refinement_level,0);
        assert_natural(b);
    }
}

#[test]
fn sharply_bounded_oblique_planar_quad_remains_one_exact_sheet(){
    let mut cage=tomo_subd::native_box(2.,2.,2.,1,1,1).unwrap();
    for p in &mut cage.vertices{
        // Exact dyadic skew transform: all six faces remain oblique planes.
        *p=Vec3::new(p.x+p.z*0.5,p.y+p.z*0.25,p.z+p.x*0.25);
    }
    let source=native(&cage,"oblique_sharp");
    let result=extract_face_with_quality(&source,&source.faces[0].id,"oblique_panel",1e-9).unwrap();
    assert_eq!(result.bodies.len(),1);
    assert_eq!(result.quality.exact_sharp_planar_faces,1);
    assert!(result.quality.tolerance_reached);
    assert_natural(&result.bodies[0]);
    // A fully sharp but warped regular bilinear patch is not mislabeled planar.
    let mut warped=cage;
    let q=warped.faces[0][0];warped.vertices[q].z+=0.125;
    assert!(matches!(sharp_quad_kind(&warped,0),Some(ExactFace::SharpBilinear)));
}


#[test]
fn permanently_sharp_warped_face_matches_actual_catmull_clark_parameter_grid(){
    let mut cage=tomo_subd::native_box(2.,2.,2.,1,1,1).unwrap();
    let q=cage.faces[0].clone();
    // Out-of-plane displacement along the face's actual initial normal.
    let n=(cage.vertices[q[1]]-cage.vertices[q[0]]).cross(cage.vertices[q[3]]-cage.vertices[q[0]]).normalize();
    cage.vertices[q[0]]=cage.vertices[q[0]]+n*0.4;
    let source=native(&cage,"warped_sharp");
    let out=extract_face_with_quality(&source,&source.faces[0].id,"warped_panel",1e-9).unwrap();
    assert_eq!(out.bodies.len(),1);
    assert_eq!(out.quality.exact_sharp_planar_faces,0);
    assert_eq!(out.quality.exact_sharp_bilinear_faces,1);
    assert_eq!(out.quality.approximation_upper_m,None);
    assert!(out.quality.tolerance_reached);
    let patch=surface(&out.bodies[0]);
    let mut actual=cage.clone();
    let mut cells=vec![[[0.,0.],[1.,0.],[1.,1.],[0.,1.]]];
    let mid=|a:[f64;2],b:[f64;2]|[(a[0]+b[0])*0.5,(a[1]+b[1])*0.5];
    for _ in 0..3 {
        actual=subdivide_once(&actual);
        let mut next=Vec::with_capacity(cells.len()*4);
        for q in cells {
            let centre=mid(q[0],q[2]);
            for i in 0..4{next.push([q[i],mid(q[i],q[(i+1)%4]),centre,mid(q[i],q[(i+3)%4])]);}
        }
        cells=next;
    }
    for (fi,q) in cells.iter().enumerate(){for i in 0..4{
        let p=actual.vertices[actual.faces[fi][i]];
        assert!((patch.evaluate(q[i][0],q[i][1])-p).length()<1e-12);
    }}
    assert_natural(&out.bodies[0]);

    let mut folded=tomo_subd::native_box(2.,2.,2.,1,1,1).unwrap();
    let q=folded.faces[0].clone();
    let a=folded.vertices[q[0]];let b=folded.vertices[q[1]];let d=folded.vertices[q[3]];
    folded.vertices[q[2]]=a+(b-a)*0.2+(d-a)*0.2;
    assert!(sharp_quad_kind(&folded,0).is_none());
}

#[test]
fn rotated_decimal_scaled_sharp_box_does_not_fall_back_to_approximation(){
    let mut cage=tomo_subd::native_box(2.15,3.23,4.17,1,1,1).unwrap();
    let (s,c)=(30_f64.to_radians()).sin_cos();
    let (t,k)=(19_f64.to_radians()).sin_cos();
    for p in &mut cage.vertices{
        let x=c*p.x-s*p.y;let y=s*p.x+c*p.y;
        *p=Vec3::new(0.15+1.13*x,0.23+0.77*(k*y-t*p.z),-0.31+1.27*(t*y+k*p.z));
    }
    let source=native(&cage,"rotated_decimal_sharp");
    let result=convert_all_with_quality(&source,"scaled_panel",1e-9).unwrap();
    assert_eq!(result.bodies.len(),6);
    assert_eq!(result.quality.exact_sharp_planar_faces+result.quality.exact_sharp_bilinear_faces,6);
    assert_eq!(result.quality.approximated_source_faces,0);
    assert!(result.quality.tolerance_reached);
    assert!(result.bodies.iter().all(|b|surface(b).degree_u==1));
}

#[test]
fn default_segmented_sharp_box_is_exact_affine_grid_and_keeps_each_panel(){
    let cage=tomo_subd::native_box(2.15,3.23,4.17,2,2,2).unwrap();
    assert_eq!(cage.faces.len(),24);
    assert!(exact_affine_grid(&cage).unwrap());
    let source=native(&cage,"default_segmented");
    let out=convert_all_with_quality(&source,"segment_panel",1e-9).unwrap();
    assert_eq!(out.bodies.len(),24);assert_eq!(out.quality.exact_affine_grid_faces,24);
    assert_eq!(out.quality.approximated_source_faces,0);
    assert_eq!(out.quality.approximation_upper_m,None);
    assert!(out.quality.tolerance_reached);
    let extracted=extract_face_with_quality(&source,&source.faces[6].id,"segment_extract",1e-9).unwrap();
    assert_eq!(extracted.bodies.len(),1);
    assert!(extracted.quality.coverage[0].affine_grid_exact);
    for (i,b) in out.bodies.iter().enumerate(){
        assert_eq!(surface(b).degree_u,1);assert!(out.quality.coverage[i].affine_grid_exact);
        assert_eq!(out.quality.coverage[i].refinement_level,0);assert_natural(b);
    }

    // Compare every actual descendant of the shared full cage, not an
    // independently smoothed/extrapolated standalone face.
    let mut actual=cage.clone();
    let mut cells=vec![[[0.,0.],[1.,0.],[1.,1.],[0.,1.]]];
    let mid=|a:[f64;2],b:[f64;2]|[(a[0]+b[0])*0.5,(a[1]+b[1])*0.5];
    for _ in 0..2{
        actual=subdivide_once(&actual);
        let mut next=Vec::with_capacity(cells.len()*4);
        for q in cells{let centre=mid(q[0],q[2]);for i in 0..4 {
            next.push([q[i],mid(q[i],q[(i+1)%4]),centre,mid(q[i],q[(i+3)%4])]);
        }}
        cells=next;
    }
    for (fi,body) in out.bodies.iter().enumerate(){
        let patch=surface(body);
        for (j,q) in cells.iter().enumerate(){for i in 0..4{
            let actual_point=actual.vertices[actual.faces[fi*cells.len()+j][i]];
            assert!((patch.evaluate(q[i][0],q[i][1])-actual_point).length()<2e-12);
        }}
    }
}

#[test]
fn affine_grid_certificate_distinguishes_nonuniform_folded_or_semisharp_cages(){
    let cage=tomo_subd::native_box(2.,2.,2.,2,2,2).unwrap();
    let mut nonuniform=cage.clone();
    let min=cage.vertices.iter().map(|p|p.x).fold(f64::INFINITY,f64::min);
    let max=cage.vertices.iter().map(|p|p.x).fold(f64::NEG_INFINITY,f64::max);
    let mid=(min+max)*0.5;
    for p in &mut nonuniform.vertices{if p.x==mid{p.x=min+(max-min)*0.3;}}
    assert!(!exact_affine_grid(&nonuniform).unwrap());
    let mut folded=cage.clone();
    let q=folded.faces[0].clone();
    let a=folded.vertices[q[0]];let b=folded.vertices[q[1]];let d=folded.vertices[q[3]];
    folded.vertices[q[2]]=a+(b-a)*0.2+(d-a)*0.2;
    assert!(!exact_affine_grid(&folded).unwrap_or(false));
    let mut semi=cage;
    *semi.creases.values_mut().next().unwrap()=0.5;
    assert!(!exact_affine_grid(&semi).unwrap());
}
