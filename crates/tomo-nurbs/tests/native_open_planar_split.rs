use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{*,edit::split_open_planar_sheet,sweep_extrude::{create_planar_srf,PlanarProfile,ProfileSegment},workbench_quantities::{metrics,Quantity},command::KernelEntityV2,validate::validate};
const T:f64=1e-9;
fn sheet()->BrepBodyV2{
    let uv=[[0.,0.],[4.,0.],[4.,3.],[0.,3.]];
    let mut b=create_planar_srf(BodyId("source".into()),&PlanarProfile{
        frame:Plane::xy(),outer:(0..4).map(|i|ProfileSegment::Line{start:uv[i],end:uv[(i+1)%4]}).collect(),
        holes:vec![vec![ProfileSegment::Arc{center:[1.,1.],radius:0.4,start_angle:0.,sweep_angle:std::f64::consts::TAU}]]
    },T).unwrap();
    let (s,c)=30_f64.to_radians().sin_cos();
    b.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(0.15,0.23,0.75),x_axis:Vec3::unit_x(),y_axis:Vec3::new(0.,c,s),normal:Vec3::new(0.,-s,c)}).unwrap();
    let edge=b.edges.iter_mut().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.y==0.&&end.y==0.)).unwrap();
    let Curve3D::Line{start,end}=edge.curve else{unreachable!()};
    let d=end-start;edge.curve=Curve3D::Line{start:start-d*0.5,end:end+d*0.5};edge.domain=ParameterRange{min:0.25,max:0.75};
    validate(&b,T).unwrap();b
}
fn area(b:&BrepBodyV2)->f64{
    let f=b.placement.frame();let (x,y,z,o)=(f.x_axis,f.y_axis,f.normal,f.origin);
    let world=[[x.x,y.x,z.x,o.x],[x.y,y.y,z.y,o.y],[x.z,y.z,z.z,o.z],[0.,0.,0.,1.]];
    let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    match metrics(&KernelEntityV2::Body{body:b.clone()},world,identity,None).area_m2{
       Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,other=>panic!("{other:?}")
    }
}
#[test]
fn tilted_sheet_has_genuine_off_cut_circular_hole_and_source_master_lineage(){
    let source=sheet();let f=source.placement.frame();
    let origin=source.placement.world_point(Vec3::new(2.5,0.,0.)).unwrap();
    let normal=f.x_axis+f.normal*0.3;
    let split=split_open_planar_sheet(&source,origin,normal,BodyId("neg".into()),BodyId("pos".into()),T).unwrap();
    let (a,b)=(&split.negative,&split.positive);
    for q in [a,b]{validate(q,T).unwrap();assert_eq!(q.placement,source.placement);assert_eq!(q.faces[0].surface,source.faces[0].surface);assert_eq!(q.faces[0].domain,source.faces[0].domain);assert_eq!(q.shells[0].kind,ShellKind::Open);}
    assert_eq!(a.faces[0].inner_loops,source.faces[0].inner_loops);assert!(b.faces[0].inner_loops.is_empty());
    let hole=a.loops.iter().find(|l|l.id==source.faces[0].inner_loops[0]).unwrap();
    assert_eq!(Some(hole),source.loops.iter().find(|l|l.id==hole.id));
    for cid in &hole.coedges{assert_eq!(a.coedges.iter().find(|c|&c.id==cid), source.coedges.iter().find(|c|&c.id==cid));}
    let master=source.edges.iter().find(|e|e.domain.min==0.25&&e.domain.max==0.75).unwrap();
    let na=a.edges.iter().find(|e|e.id==master.id).unwrap();let pb=b.edges.iter().find(|e|e.id==master.id).unwrap();
    assert_eq!(na.curve,master.curve);assert_eq!(pb.curve,master.curve);assert!((na.domain.max-pb.domain.min).abs()<T||(pb.domain.max-na.domain.min).abs()<T);
    assert!(split.evolution.split.iter().any(|x|x.from.entity==TopologyId::Edge(master.id.clone())&&x.into.len()==2));
    assert!(split.evolution.preserved.iter().any(|x|x.from.entity==TopologyId::Loop(hole.id.clone())&&x.to.body==a.id));
    let seam=|q:&BrepBodyV2|q.edges.iter().find(|e|e.id.0.ends_with("/seam")).unwrap().curve.clone();
    assert_eq!(seam(a),seam(b));
    assert!((area(a)-(7.5-std::f64::consts::PI*0.16)).abs()<1e-8);assert!((area(b)-4.5).abs()<1e-8);
    assert!((area(a)+area(b)-area(&source)).abs()<1e-8);
    assert!(split_open_planar_sheet(&source,source.placement.world_point(Vec3::new(1.4,0.,0.)).unwrap(),normal,BodyId("x".into()),BodyId("y".into()),T).is_err());
}

#[test]
fn diagonal_section_in_the_actual_inclined_support_conserves_exact_trim_area(){
    let source=sheet();let f=source.placement.frame();
    let origin=source.placement.world_point(Vec3::new(2.,0.,0.)).unwrap();
    let normal=f.x_axis+f.y_axis*0.5+f.normal*0.3;
    // In source coordinates, the exact analytic cut is u+0.5v=2.
    let split=split_open_planar_sheet(&source,origin,normal,BodyId("diagonal-neg".into()),BodyId("diagonal-pos".into()),T).unwrap();
    let (a,b)=(&split.negative,&split.positive);
    let expected_hole=std::f64::consts::PI*0.16;
    assert!((area(a)-(3.75-expected_hole)).abs()<1e-8);
    assert!((area(b)-8.25).abs()<1e-8);
    assert!((area(a)+area(b)-area(&source)).abs()<1e-8);
    for q in [a,b]{
        validate(q,T).unwrap();
        let seam=q.edges.iter().find(|e|e.id.0.ends_with("/seam")).unwrap();
        let Curve3D::Line{start,end}=seam.curve else{panic!("native seam line")};
        for p in [start,end]{
            assert!((p.x+p.y*0.5-2.).abs()<T);
            let world=source.placement.world_point(p).unwrap();
            assert!((world-origin).dot(normal.normalize()).abs()<T);
        }
    }
}

#[test]
fn section_through_circular_hole_retains_true_arc_notches_on_each_open_half(){
    let source=sheet();let f=source.placement.frame();
    let origin=source.placement.world_point(Vec3::new(1.,0.,0.)).unwrap();
    let normal=f.x_axis+f.normal*0.3;
    let split=split_open_planar_sheet(&source,origin,normal,BodyId("center-neg".into()),BodyId("center-pos".into()),T).unwrap();
    let (a,b)=(&split.negative,&split.positive);
    for q in [a,b]{
        validate(q,T).unwrap();assert!(q.faces[0].inner_loops.is_empty());assert_eq!(q.loops.len(),1);assert_eq!(q.placement,source.placement);
        let arcs:Vec<_>=q.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{..})).collect();
        assert_eq!(arcs.len(),2);assert!(arcs.iter().all(|e|source.edges.iter().any(|s|s.id==e.id&&s.curve==e.curve)));
        assert!(q.coedges.iter().filter(|c|matches!(c.pcurve,PCurve2D::Arc{..})).count()==2);
        assert_eq!(q.edges.iter().filter(|e|e.id.0.contains("/seam/")).count(),2);
    }
    assert!((area(a)-(3.-std::f64::consts::PI*0.08)).abs()<1e-8);
    assert!((area(b)-(9.-std::f64::consts::PI*0.08)).abs()<1e-8);
    assert!((area(a)+area(b)-area(&source)).abs()<1e-8);
    for e in a.edges.iter().filter(|e|e.id.0.contains("/seam/")){
        let twin=b.edges.iter().find(|x|x.id==e.id).unwrap();
        assert_eq!(e.curve,twin.curve);
    }
    assert!(split.evolution.deleted.iter().any(|r|r.entity==TopologyId::Loop(source.faces[0].inner_loops[0].clone())));
}
#[test]
fn two_crossings_of_one_authored_arc_keep_all_three_real_master_intervals_and_lineage(){
    let source=sheet();let f=source.placement.frame();
    let origin=source.placement.world_point(Vec3::new(0.,1.2,0.)).unwrap();
    let normal=f.y_axis+f.normal*0.3;
    let split=split_open_planar_sheet(&source,origin,normal,BodyId("offset-neg".into()),BodyId("offset-pos".into()),T).unwrap();
    let (a,b)=(&split.negative,&split.positive);
    let r=0.4_f64;let d=0.2_f64;let cap=r*r*(d/r).acos()-d*(r*r-d*d).sqrt();
    assert!((area(a)-(4.8-std::f64::consts::PI*r*r+cap)).abs()<1e-8);
    assert!((area(b)-(7.2-cap)).abs()<1e-8);
    assert!((area(a)+area(b)-area(&source)).abs()<1e-8);
    for q in [a,b]{validate(q,T).unwrap();assert!(q.faces[0].inner_loops.is_empty());}
    let lineage=split.evolution.split.iter().find(|r|matches!(&r.from.entity,TopologyId::Edge(_))&&r.into.len()==3).expect("one original arc yields three distinct authored intervals");
    let TopologyId::Edge(old_id)=&lineage.from.entity else{unreachable!()};
    let old=source.edges.iter().find(|e|&e.id==old_id).unwrap();
    assert!(matches!(old.curve,Curve3D::Arc{..}));
    let mut spans=vec![];
    for p in &lineage.into{
        let TopologyId::Edge(id)=&p.entity else{panic!("edge lineage required")};
        let q=if p.body==a.id{a}else{b};let e=q.edges.iter().find(|e|&e.id==id).unwrap();
        assert_eq!(e.curve,old.curve);spans.push(e.domain);
    }
    spans.sort_by(|a,b|a.min.total_cmp(&b.min));
    assert!((spans[0].min-old.domain.min).abs()<T&& (spans[2].max-old.domain.max).abs()<T);
    assert!((spans[0].max-spans[1].min).abs()<T&& (spans[1].max-spans[2].min).abs()<T);
}
