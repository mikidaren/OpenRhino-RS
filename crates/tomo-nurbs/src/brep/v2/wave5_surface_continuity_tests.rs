use super::{match_surfaces, merge_surfaces};
use crate::brep::v2::{
    extra_surface_ops::build_exact_nurbs_sheet_body, tessellate::tessellate, BodyId,
    BrepBodyV2, EdgeId, Orientation, RigidPlacement, Surface3D,
};
use crate::{ControlPoint, NurbsSurface};
use tomo_geom::{Plane, Vec3};

fn sheet(id: &str, du: usize, dv: usize, map: impl Fn(f64, f64) -> (Vec3, f64)) -> BrepBodyV2 {
    let mut points = Vec::new();
    for iu in 0..=du {
        for iv in 0..=dv {
            let (pos, weight) = map(iu as f64 / du as f64, iv as f64 / dv as f64);
            points.push(ControlPoint { pos, weight });
        }
    }
    let s = NurbsSurface::new(
        du, dv,
        [vec![0.0; du+1], vec![1.0; du+1]].concat(),
        [vec![0.0; dv+1], vec![1.0; dv+1]].concat(),
        du+1, dv+1, points,
    ).unwrap();
    build_exact_nurbs_sheet_body(BodyId(id.into()), s, false).unwrap()
}

fn surface(b: &BrepBodyV2) -> &NurbsSurface {
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else { panic!("missing exact surface") };
    surface
}

fn world(b: &BrepBodyV2, u: f64, v: f64) -> Vec3 {
    b.placement.world_point(surface(b).evaluate(u,v)).unwrap()
}

fn near(a: Vec3,b: Vec3) {
    assert!(a.distance(b) < 1e-7, "{a:?} != {b:?}");
}

fn display(b:&BrepBodyV2) {
    assert_eq!(b.edges.len(),4);
    let d=tessellate(b,0.015).unwrap();
    assert!(!d.mesh.indices.is_empty()&&!d.mesh.edges.is_empty()&&!d.edge_segment_ids.is_empty());
}

#[test]
fn match_g0_g1_g2_with_rational_placed_patch_and_opposite_edge() {
    let mut a=sheet("a",3,2, |u,v| (Vec3::new(u, v, u*v*0.07), 0.9+v*0.2));
    let mut b=sheet("b",3,2, |u,v| (Vec3::new(1.17+u, v, 0.13+u*u*0.23+v*u*0.2), 1.2+v*0.15+u*0.05));
    let placement=RigidPlacement::try_from(Plane::from_origin_normal(Vec3::new(14.,-23.,7.),Vec3::new(1.,2.,3.))).unwrap();
    a.placement=placement;
    b.placement=placement;
    a.faces[0].orientation=Orientation::Reversed;
    for mode in 0..=2 {
        let got=match_surfaces(&a,&b,Some(&EdgeId("a:e1".into())),Some(&EdgeId("b:e3".into())),mode,false).unwrap();
        assert_eq!(got.len(),1);
        let result=&got[0];
        assert_eq!(result.id,a.id);
        assert_eq!(result.faces[0].orientation,Orientation::Reversed);
        for i in 0..=20 {
            let t=i as f64/20.0;
            near(world(result,0.,t),world(&a,0.,t));
            near(world(result,1.,t),world(&b,0.,t));
            let a_s=surface(result);
            let b_s=surface(&b);
            if mode>=1 {
                let (_, au, av)=a_s.derivatives(1.,t);
                let (_, bu, bv)=b_s.derivatives(0.,t);
                near(au.cross(av).normalize(),bu.cross(bv).normalize());
            }
            if mode==2 {
                let (_,au,av,auu,avv,auv)=a_s.second_derivatives_with_mixed(1.,t);
                let (_,bu,bv,buu,bvv,buv)=b_s.second_derivatives_with_mixed(0.,t);
                let ra=1./au.length();
                let rb=1./bu.length();
                near(au*ra,bu*rb);
                near(av,bv);
                near(auu*(ra*ra),buu*(rb*rb));
                near(avv,bvv);
                near(auv*ra,buv*rb);
            }
        }
        display(result);
    }
}

#[test]
fn average_moves_both_edges_to_same_seam_without_moving_other_edges() {
    let a=sheet("a",1,1, |u,v| (Vec3::new(u, v, 0.), 1.));
    let b=sheet("b",2,2, |u,v| (Vec3::new(1.2+u, v, 0.2), 1.));
    let out=match_surfaces(&a,&b,None,None,2,true).unwrap();
    assert_eq!(out.len(),2);
    for t in [0.0,0.27,0.7,1.0] {
        near(world(&out[0],1.,t),Vec3::new(1.1,t,0.1));
        near(world(&out[0],1.,t),world(&out[1],0.,t));
        near(world(&out[0],0.,t),world(&a,0.,t));
        near(world(&out[1],1.,t),world(&b,1.,t));
    }
    display(&out[0]);
    display(&out[1]);
}

#[test]
fn merge_sharp_reproduces_two_compatible_rational_patches_and_preserves_four_outer_edges() {
    let a=sheet("a",2,2, |u,v| (Vec3::new(u, v, 0.), 1.+v*0.4));
    // Seam on V-min, tangent orientation reversed, with unequal normal degree.
    let b=sheet("b",2,3, |u,v| (Vec3::new(1.+v,1.-u,v*v*0.5), 2.+(1.-u)*0.8));
    let merged=merge_surfaces(&a,&b,Some(&EdgeId("a:e1".into())),Some(&EdgeId("b:e0".into())),false).unwrap();
    assert_eq!(merged.id,a.id);
    let s=surface(&merged);
    let seam=s.knots_u.iter().copied().find(|k|*k>0.&&*k<1.).unwrap();
    for u in [0.0,0.15,0.64,1.0] {
        for t in [0.,0.31,0.78,1.] {
            near(world(&merged,u*seam,t),world(&a,u,t));
            near(world(&merged,seam+u*(1.-seam),t),world(&b,1.-t,u));
        }
    }
    display(&merged);
}

#[test]
fn merge_smooth_removes_kink_and_keeps_remote_boundaries() {
    let a=sheet("a",1,1, |u,v| (Vec3::new(u, v, 0.), 1.));
    let b=sheet("b",1,1, |u,v| (Vec3::new(1.+u, v, u*0.6), 1.));
    let out=merge_surfaces(&a,&b,None,None,true).unwrap();
    let s=surface(&out);
    let seam=s.knots_u.iter().copied().find(|k|*k>0.&&*k<1.).unwrap();
    for v in [0.,0.28,0.81,1.] {
        near(world(&out,0.,v),world(&a,0.,v));
        near(world(&out,1.,v),world(&b,1.,v));
        let (_, l_u,l_v)=s.derivatives(seam-1e-9,v);
        let (_, r_u,r_v)=s.derivatives(seam+1e-9,v);
        near(l_u.cross(l_v).normalize(),r_u.cross(r_v).normalize());
    }
    display(&out);
}

#[test]
fn merge_reports_open_gap_without_writing_geometry() {
    let a=sheet("a",1,1, |u,v| (Vec3::new(u,v,0.),1.));
    let b=sheet("b",1,1, |u,v| (Vec3::new(3.+u,v,0.),1.));
    assert!(merge_surfaces(&a,&b,None,None,false).is_err());
}

#[test]
fn merge_refines_distinct_interior_knot_vectors_without_refitting() {
    let a = sheet("a", 2, 2, |u, v| (Vec3::new(u,v,u*v*0.125), 1.+v*0.25));
    let b = sheet("b", 3, 2, |u, v| (Vec3::new(1.+u,v,v*0.125+u*u*0.3), 3.+v*0.75));
    let refine = |body: BrepBodyV2, knot| {
        let s = super::map_rows(surface(&body).clone(), |c| Ok(c.insert_knot(knot)?)).unwrap();
        build_exact_nurbs_sheet_body(body.id,s,false).unwrap()
    };
    let a = refine(a,0.29);
    let b = refine(b,0.43);
    let merged = merge_surfaces(&a,&b,None,None,false).unwrap();
    let s = surface(&merged);
    assert!(s.knots_v.contains(&0.29) && s.knots_v.contains(&0.43));
    let seam = s.knots_u.iter().copied().find(|k| *k>0.&&*k<1.).unwrap();
    for t in [0.,0.18,0.56,1.] {
        for v in [0.,0.29,0.37,0.43,0.81,1.] {
            near(world(&merged,t*seam,v),world(&a,t,v));
            near(world(&merged,seam+t*(1.-seam),v),world(&b,t,v));
        }
    }
    display(&merged);
}

#[test]
fn match_uses_each_body_pose_and_keeps_relative_survey_geometry() {
    let mut a = sheet("a",3,2,|u,v|(Vec3::new(u,v,u*0.2),1.));
    let mut b = sheet("b",3,2,|u,v|(Vec3::new(1.1+u,v,0.3+u*0.45),1.));
    a.placement = RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(40_000_000.,-2_000_000.,15.), Vec3::new(1.,2.,3.)
    )).unwrap();
    let b_pose = RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(40_000_001.,-2_000_000.3,15.2), Vec3::new(2.,1.,4.)
    )).unwrap();
    let mut b_surface = surface(&b).clone();
    super::reframe(&mut b_surface,a.placement,b_pose).unwrap();
    b=build_exact_nurbs_sheet_body(b.id,b_surface,false).unwrap();
    b.placement=b_pose;
    let out=match_surfaces(&a,&b,None,None,1,true).unwrap();
    assert_eq!(out[0].placement,a.placement);
    assert_eq!(out[1].placement,b.placement);
    for t in [0.0,0.27,0.7,1.0] {
        near(world(&out[0],1.,t),world(&out[1],0.,t));
        near(world(&out[0],0.,t),world(&a,0.,t));
        near(world(&out[1],1.,t),world(&b,1.,t));
    }
}

#[test]
fn merge_uses_actual_boundaries_of_two_skew_planar_quads() {
    use crate::brep::v2::sweep_extrude::{create_planar_srf,PlanarProfile,ProfileSegment};
    let frame=Plane::from_origin_normal(Vec3::new(5.,8.,12.),Vec3::new(1.,-2.,3.));
    let quad=|name:&str,points:[[f64;2];4]| {
        let outer=(0..4).map(|i|ProfileSegment::Line {start:points[i],end:points[(i+1)%4]}).collect();
        create_planar_srf(BodyId(name.into()),&PlanarProfile {frame,outer,holes:vec![]},1e-9).unwrap()
    };
    let a=quad("plane-a",[[0.,0.],[2.,0.3],[2.4,1.8],[-0.2,1.2]]);
    let b=quad("plane-b",[[2.,0.3],[4.,0.1],[4.2,2.2],[2.4,1.8]]);
    let matched=match_surfaces(&a,&b,None,None,0,false).unwrap();
    assert_eq!(matched[0].faces[0].id,a.faces[0].id);
    for e in &a.edges {assert!(matched[0].edges.iter().any(|m|m.id==e.id));}
    let joined=merge_surfaces(&a,&b,None,None,false).unwrap();
    let s=surface(&joined);
    let seam=s.knots_u.iter().copied().find(|k| *k>0.&&*k<1.).unwrap();
    let start=frame.origin+frame.x_axis*2.+frame.y_axis*0.3;
    let end=frame.origin+frame.x_axis*2.4+frame.y_axis*1.8;
    for t in [0.,0.21,0.68,1.] {near(world(&joined,seam,t),start*(1.-t)+end*t);}
    display(&joined);
}
