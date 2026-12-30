//! Deterministic public command robustness probes. Failed commands may not
//! mutate the native archive; accepted bodies must retain valid topology.
use std::panic::{catch_unwind, AssertUnwindSafe};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EdgeTargetV2, EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, ShellBoundaryV2},
    extra_surface_ops::ExtraSurfaceOpV2,
    session::KernelSessionV2,
    validate, BodyId, FaceId, RigidPlacement, ShellId,
};
const VALUES: [f64; 12] = [
    0., -0.37, 0.13, 0.71, 1.99999, 2., 3.14159, 10000.,
    1e100, f64::MAX, f64::INFINITY, f64::NAN,
];
fn id(s:&str)->BodyId { BodyId(s.into()) }
fn entity(s:&str)->EntityIdV2 { EntityIdV2(s.into()) }
#[derive(Default)]
struct Counts { accepted:usize, refused:usize, panic:usize, wrong:usize }
fn probe(s:&mut KernelSessionV2, edit:Cmd, invalid:bool, label:&str,c:&mut Counts) {
    let before=s.export_checkpoint_json().unwrap();
    match catch_unwind(AssertUnwindSafe(|| s.execute(edit))) {
        Err(_) => {c.panic+=1; eprintln!("kernel_input_panic {label}");}
        Ok(Err(_)) => {
            c.refused+=1;
            assert_eq!(s.export_checkpoint_json().unwrap(),before,"{label}: atomic rejection");
        }
        Ok(Ok(_)) => {
            c.accepted+=1;
            if invalid {c.wrong+=1; eprintln!("kernel_input_invalid_accepted {label}");}
            for (_,e) in s.entities() {
                if let Some(b)=e.body() {
                    validate::validate(b,1e-9).unwrap_or_else(|err|panic!("{label}: accepted invalid body {err}"));
                }
            }
        }
    }
}
fn stock(seed:usize)->KernelSessionV2 {
    let mut s=KernelSessionV2::new("kernel-input-robustness").unwrap();
    let origin=Vec3::new((seed as f64)*317.03,-2180.13,42.6);
    let frame=if seed%2==1 {
        Plane::from_origin_normal(origin,Vec3::new(0.3,1.7,3.14159))
    } else { Plane {origin,..Plane::xy()} };
    s.execute(Cmd::Box{id:id("stock"),placement:RigidPlacement::try_from(frame).unwrap(),width:4.,depth:3.,height:5.}).unwrap();
    s
}
fn report(family:&str,c:&Counts,n:usize) {
    println!("kernel_input family={family} samples={n} accepted={} refused={} panic={} wrong_invalid={}",c.accepted,c.refused,c.panic,c.wrong);
    assert_eq!(c.accepted+c.refused+c.panic,n);
    assert_eq!((c.panic,c.wrong),(0,0),"{family}: native crash or invalid acceptance");
}
#[test]
fn scalar_feature_input_paths_no_unwind_or_partial_writes() {
    for family in ["fillet","chamfer","shell","offset","push_pull"] {
        let mut count=Counts::default();
        for (seed,value) in VALUES.iter().copied().enumerate() {
            let mut session=stock(seed);
            let b=session.body(&entity("stock")).unwrap();
            // Real selected edge/face IDs, not a missing-ID-only negative control.
            let edge=b.edges[0].id.clone();
            let face=b.faces[1].id.clone();
            let target=EdgeTargetV2{body:id("stock"),edge};
            let ft=FaceTargetV2{body:id("stock"),face};
            let (edit,invalid)=match family {
                "fillet"=>(Cmd::FilletEdge{target,radius:value,new_face:FaceId("roll".into())},!value.is_finite()||value<=0.),
                "chamfer"=>(Cmd::ChamferEdge{target,distance:value,new_face:FaceId("bevel".into())},!value.is_finite()||value<=0.),
                "shell"=>(Cmd::ShellSolid{body:id("stock"),inward_thickness:value,boundary:ShellBoundaryV2::Sealed{void_shell:ShellId("void".into())}},!value.is_finite()||value<=0.),
                "offset"=>(Cmd::OffsetSolid{body:id("stock"),signed_distance:value},!value.is_finite()),
                "push_pull"=>(Cmd::PushPull{target:ft,signed_distance:value},!value.is_finite()),
                _=>unreachable!(),
            };
            probe(&mut session,edit,invalid,&format!("{family}/{seed}"),&mut count);
        }
        report(family,&count,VALUES.len());
    }
}
fn op(op:ExtraSurfaceOpV2)->Cmd {
    Cmd::ExtraSurfaceOp{op,output_prefix:"surface".into(),layer:None,object_ids:None}
}
#[test]
fn surface_grid_dimension_overflow_and_real_invalid_plane_inputs_are_atomic() {
    let mut count=Counts::default();
    let samples=[
        op(ExtraSurfaceOpV2::SrfPtGrid{u_count:usize::MAX/2+1,v_count:3,points:vec![],degree_u:1,degree_v:1}),
        op(ExtraSurfaceOpV2::SrfPtGrid{u_count:usize::MAX,v_count:usize::MAX,points:vec![],degree_u:1,degree_v:1}),
        op(ExtraSurfaceOpV2::SrfPtGrid{u_count:3,v_count:2,points:vec![],degree_u:1,degree_v:1}),
        op(ExtraSurfaceOpV2::PlaneThroughPt{points:vec![Vec3::zero(),Vec3::unit_x(),Vec3::unit_x()*2.]}),
        op(ExtraSurfaceOpV2::PlaneThroughPt{points:vec![Vec3::zero(),Vec3::unit_x(),Vec3::new(f64::NAN,1.,0.)]}),
        op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::zero(),size:1.}),
        op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::unit_z(),size:0.}),
        op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::unit_z(),size:f64::INFINITY}),
        op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::unit_z(),size:f64::NAN}),
    ];
    let n=samples.len();
    for (i,edit) in samples.into_iter().enumerate() {
        let mut s=stock(i);
        probe(&mut s,edit,true,&format!("surface_invalid/{i}"),&mut count);
    }
    report("surface_invalid",&count,n);
    // Ordinary positive millimetre sheets must not be artificially snapped to
    // a minimum size; this is a real product command, not a synthetic fixture.
    for size in [0.001,0.0037,0.05,3.14159] {
        let mut s=KernelSessionV2::new("real-small-plane").unwrap();
        s.execute(op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::unit_z(),size})).unwrap();
        let b=s.body(&entity("surface_1")).unwrap();
        let tomo_nurbs::brep::v2::Surface3D::NurbsSurface{surface}=&b.faces[0].surface else {panic!("lost native surface")};
        let (u0,u1)=surface.domain_u(); let(v0,v1)=surface.domain_v();
        assert!((surface.evaluate(u0,v0).distance(surface.evaluate(u1,v0))-size).abs()<1e-12);
        assert!((surface.evaluate(u0,v0).distance(surface.evaluate(u0,v1))-size).abs()<1e-12);
    }
}

#[test]
fn boolean_extrusion_and_mixed_cut_input_paths_are_atomic() {
    use tomo_nurbs::brep::v2::{
        boolean::ops::BooleanOpV2,
        command::FaceTargetV2,
        session::session_document::AuthoredProfileV2,
        sweep_extrude::ProfileSegment,
    };
    let mut count=Counts::default();
    // Valid rotated/translated solids, true intersection, disjoint/near-contact,
    // wrong same-operand command. The existing blind Boolean suite measures
    // every recognized positive; this probe focuses on no unwind/atomicity.
    for (seed,delta) in [0.00001,0.006,1.7,4.,4.00001,9.,-4.,-3.14159].into_iter().enumerate() {
        for operation in [BooleanOpV2::Difference,BooleanOpV2::Intersection,BooleanOpV2::Union] {
            let mut s=stock(seed);
            let b=s.body(&entity("stock")).unwrap();
            let pose=b.placement;
            let frame=pose.frame();
            let shifted=RigidPlacement::try_from(Plane{origin:pose.world_point(Vec3::new(delta,0.,0.)).unwrap(),..frame}).unwrap();
            s.execute(Cmd::Box{id:id("tool"),placement:shifted,width:2.,depth:3.,height:5.}).unwrap();
            probe(&mut s,Cmd::Boolean{operation,left:id("stock"),right:id("tool")},false,&format!("boolean/{seed}/{operation:?}"),&mut count);
        }
    }
    report("boolean_conditioning",&count,24);
    let mut count=Counts::default();
    for (name,ring,invalid) in [
        ("bow_tie",[[0.,0.],[2.,2.],[0.,2.],[2.,0.]],true),
        ("zero_area",[[0.,0.],[1.,0.],[2.,0.],[3.,0.]],true),
        ("zero_edge",[[0.,0.],[2.,0.],[2.,0.],[0.,2.]],false),
    ] {
        let mut s=stock(0);
        let profile=AuthoredProfileV2{frame:RigidPlacement::try_from(Plane::xy()).unwrap(),
            outer:(0..4).map(|i|ProfileSegment::Line{start:ring[i],end:ring[(i+1)%4]}).collect(),
            holes:vec![]};
        probe(&mut s,Cmd::ExtrudeProfile{id:id("bad-profile"),profile,displacement:Vec3::new(0.,0.,2.)},invalid,name,&mut count);
    }
    // A malformed finite-plane cutter cannot be confused with a valid
    // separately owned open rectangular face.
    for seed in 0..3 {
        let mut s=stock(seed);
        let fid=s.body(&entity("stock")).unwrap().faces[0].id.clone();
        s.execute(op(ExtraSurfaceOpV2::CutPlane{origin:Vec3::zero(),normal:Vec3::unit_z(),size:4.})).unwrap();
        let cutter=s.body(&entity("surface_1")).unwrap().faces[0].id.clone();
        probe(&mut s,Cmd::SplitMixedSurfaces{
            patch:FaceTargetV2{body:id("stock"),face:fid},
            plane:FaceTargetV2{body:id("surface_1"),face:cutter},
            outputs:[["l","h"],["a","b"]].map(|p|p.map(id)),
        },true,"closed stock is not an isolated open patch",&mut count);
    }
    report("malformed_profiles_and_mixed_cut",&count,6);
}
