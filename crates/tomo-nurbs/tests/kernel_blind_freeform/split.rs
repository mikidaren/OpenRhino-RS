//! Exact spatial seams with non-binary source chart parameters.
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{ControlPoint, NurbsSurface};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, KernelOutputV2},
    extra_surface_ops::build_exact_nurbs_sheet_body,
    session::KernelSessionV2,
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    tessellate, validate, BodyId, Curve3D, RigidPlacement, ShellKind, Surface3D,
};

fn id(s: &str) -> BodyId { BodyId(s.into()) }
fn close(a: f64,b: f64) { assert!((a-b).abs()<2e-8, "{a} vs {b}"); }

#[test]
fn linear_transverse_nonbinary_parameter_splits_true_curved_roof_and_cutter() {
    for seed in 0..9 {
        let width = 10. + 5. * f64::from(seed);
        // Last case has an exact dyadic normalized root, but the
        // authored affine image 1.25 + 2^-53 lies between binary64s.
        let (cut, ku) = if seed == 8 {
            let hi = f64::from_bits(2f64.to_bits()+1);
            (width / 4., vec![1., 1., hi, hi])
        } else {
            (width / 10. * if seed % 2 == 0 { 3. } else { 7. }, vec![0.,0.,1.,1.])
        };
        let high = width / 4. + 6.;
        let surface = NurbsSurface::new(1,2,ku,vec![0.,0.,0.,1.,1.,1.],2,3,
            (0..2).flat_map(|i| (0..3).map(move |j| ControlPoint::new(
                Vec3::new(width * i as f64,2. * j as f64,2. + width/4. * i as f64 + if j==1 {2.} else {0.}),1.
            ))).collect()).unwrap();
        let mut roof = build_exact_nurbs_sheet_body(id("roof"),surface,false).unwrap();
        let uv = [[0.,0.],[4.,0.],[4.,high],[0.,high]];
        let mut cutter = create_planar_srf(id("cutter"), &PlanarProfile{
            frame:Plane{origin:Vec3::new(cut,0.,0.),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_z(),normal:Vec3::unit_x()},
            outer:(0..4).map(|i| ProfileSegment::Line{start:uv[i],end:uv[(i+1)%4]}).collect(),holes:vec![]},1e-9).unwrap();
        let placement = RigidPlacement::try_from(Plane::from_origin_normal(
            Vec3::new(3500.37+f64::from(seed),-2180.13,42.6),
            Vec3::new(0.3,1.7,3.14159))).unwrap();
        roof.placement=placement;
        cutter.placement=placement;
        let mut session=KernelSessionV2::new("rational-cut-blind").unwrap();
        session.import_bodies_atomic_at(0,vec![roof.clone(),cutter.clone()]).unwrap();
        let outputs=[["lower","upper"],["plane-low","plane-high"]].map(|x|x.map(id));
        let edit=Cmd::SplitMixedSurfaces{
            patch:FaceTargetV2{body:roof.id.clone(),face:roof.faces[0].id.clone()},
            plane:FaceTargetV2{body:cutter.id.clone(),face:cutter.faces[0].id.clone()},
            outputs:outputs.clone()};
        let before=session.export_checkpoint_json().unwrap();
        let rev=session.revision();
        let res=session.execute(Cmd::Preview{owner:"blind-roof-cut".into(),base_revision:rev,edit:Box::new(edit)}).unwrap();
        let KernelOutputV2::Preview{lease,..}=res.output else {panic!("missing native section preview")};
        assert_eq!(session.export_checkpoint_json().unwrap(),before);
        let bodies=outputs.iter().flatten().map(|id|{
            session.preview_entity(&lease,&EntityIdV2::from(id)).unwrap().unwrap().body().unwrap().clone()
        }).collect::<Vec<_>>();
        let mut shared=Vec::new();
        for (i,b) in bodies.iter().enumerate(){
            validate::validate(b,1e-9).unwrap();
            assert_eq!(b.placement,placement);
            assert_eq!(b.shells[0].kind,ShellKind::Open);
            let display=tessellate::tessellate(b,0.001).unwrap();
            assert_eq!(display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),b.faces.iter().map(|f|&f.id).collect());
            assert_eq!(display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),b.edges.iter().map(|e|&e.id).collect());
            let master=b.edges.iter().find_map(|e|match &e.curve{
                Curve3D::NurbsCurve{curve} if curve.control_points.iter().all(|p|p.pos.x==cut) && curve.control_points.len()==3=>Some(curve),
                _=>None
            }).expect("real curved shared cut master");
            for j in 0..=16{
                let v=f64::from(j)/16.;
                let p=master.evaluate(v);
                assert!(p.distance(Vec3::new(cut,4.*v,2.+cut/4.+4.*v*(1.-v)))<1e-10);
            }
            shared.push(master.clone());
            if i<2 {
                let Surface3D::NurbsSurface{surface}=&b.faces[0].surface else{panic!("lost true roof")};
                let (u0,u1)=surface.domain_u(); let (v0,v1)=surface.domain_v();
                let mut sum=0.;
                // Actual surface Jacobian integrated with composite Simpson,
                // independently compared with the closed form for the graph.
                for j in 0..=1024 {
                    let v=f64::from(j)/1024.;
                    let (_,du,dv)=surface.derivatives((u0+u1)/2.,v0+(v1-v0)*v);
                    let weight=if j==0||j==1024{1.}else if j%2==0{2.}else{4.};
                    sum+=weight*du.cross(dv).length()*(u1-u0)*(v1-v0);
                }
                let w=if i==0{cut}else{width-cut};
                let c:f64=1.+1./16.;
                let area=2.*w*((1.+c).sqrt()+c*(1./c.sqrt()).asinh());
                close(sum/(1024.*3.),area);
            }
        }
        assert!(shared.windows(2).all(|w|w[0]==w[1]));
        assert_eq!(session.execute(Cmd::CommitPreview{lease}).unwrap().revision,rev+1);
        let archived=session.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("rational-cut-cold",&archived).unwrap();
        cold.execute(Cmd::Undo{}).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&roof.id)).unwrap(),&roof);
        assert_eq!(cold.body(&EntityIdV2::from(&cutter.id)).unwrap(),&cutter);
        cold.execute(Cmd::Redo{}).unwrap();
        for b in bodies{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),&b);}
        println!("freeform_split seed={seed} exact curved four-sheet result, analytic area, history");
    }
}
