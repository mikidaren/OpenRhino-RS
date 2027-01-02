use super::*;

fn v(x: f64, y: f64) -> Vec3 { Vec3::new(x, y, 0.) }
fn parabola(points: [(f64, f64); 3], weights: [f64; 3], domain: [f64; 2]) -> NurbsCurve {
    let [a,b] = domain;
    NurbsCurve::new(2, vec![a,a,a,b,b,b],
        points.into_iter().zip(weights).map(|((x,y),w)| ControlPoint::new(v(x,y),w)).collect(), false).unwrap()
}
fn entity(curve: NurbsCurve) -> Curve3D { Curve3D::NurbsCurve { curve } }

fn assert_g1_average(a: &NurbsCurve, b: &NurbsCurve, a_end: bool, b_end: bool) {
    let (a1, b1) = match_curve(&entity(a.clone()), &entity(b.clone()), 1, true).unwrap();
    let (Curve3D::NurbsCurve { curve: a1 }, Some(Curve3D::NurbsCurve { curve: b1 })) = (a1,b1)
        else { panic!("expected both rational output curves"); };
    let param = |c: &NurbsCurve, end| if end {c.domain().1} else {c.domain().0};
    let au = param(a, a_end); let bu = param(b, b_end);
    let meet = v(3., 1.);
    assert!(a1.evaluate(au).distance(meet) < 1e-13);
    assert!(b1.evaluate(bu).distance(meet) < 1e-13);
    // Into the selected endpoint on A, out of the selected endpoint on B.
    let da = match_regular_direction(a1.derivative(au) * if a_end {1.} else {-1.}).unwrap();
    let db = match_regular_direction(b1.derivative(bu) * if b_end {-1.} else {1.}).unwrap();
    assert!(da.dot(db) > 0. && da.cross(db).length() < 1e-13);
    assert!(b.derivative(bu).distance(b1.derivative(bu)) < 1e-12);
    for (old, new, end) in [(a, &a1, a_end), (b, &b1, b_end)] {
        assert_eq!(old.knots, new.knots);
        let far = if end {0} else {2};
        assert_eq!(old.control_points[far].pos, new.control_points[far].pos);
        for (x,y) in old.control_points.iter().zip(&new.control_points) {
            assert_eq!(x.weight, y.weight);
        }
    }
}

#[test]
fn match_g1_average_preserves_rational_tangent_in_both_operand_orders_and_endpoint_orientations() {
    let a = parabola([(0.,0.), (1.,0.), (2.,0.)], [1., 2., 1.], [2., 4.]);
    let b = parabola([(4.,2.), (4.,3.), (6.,4.)], [1., 3., 1.], [-1., 3.]);
    for reverse_a in [false,true] {
        for reverse_b in [false,true] {
            let aa = if reverse_a { a.reverse() } else { a.clone() };
            let bb = if reverse_b { b.reverse() } else { b.clone() };
            assert_g1_average(&aa, &bb, !reverse_a, reverse_b);
            assert_g1_average(&bb, &aa, reverse_b, !reverse_a);
        }
    }
}

#[test]
fn match_g1_without_average_retains_target_and_the_old_join() {
    let a = entity(parabola([(0.,0.), (1.,0.), (2.,0.)], [1.;3], [0., 1.]));
    let b = entity(parabola([(4.,2.), (4.,3.), (6.,4.)], [1.;3], [0., 1.]));
    let (a1, b1) = match_curve(&a,&b,1,false).unwrap();
    assert!(b1.is_none());
    let Curve3D::NurbsCurve { curve: a1 } = a1 else { panic!("expected a native curve"); };
    assert_eq!(a1.end_point(), v(4.,2.));
    assert_eq!(a1.derivative(1.), v(0.,2.));
}

#[test]
fn match_g1_average_uses_a_stationary_targets_geometric_tangent() {
    let a = entity(parabola([(0.,0.), (1.,0.), (2.,0.)], [1.;3], [0.,1.]));
    let b = entity(parabola([(4.,2.), (4.,2.), (6.,4.)], [1.;3], [0.,1.]));
    let (a,b)=match_curve(&a,&b,1,true).unwrap();
    let (Curve3D::NurbsCurve {curve:a},Some(Curve3D::NurbsCurve {curve:b}))=(a,b)
        else{panic!("native matched curves");};
    assert_eq!(a.end_point(),b.start_point());
    assert_eq!(b.end_point(),v(6.,4.));
    let (da,db)=(a.derivative(1.),b.derivative(0.));
    assert!(da.dot(db)>0. && da.cross(db).length()<1e-13);
    assert_eq!(db.x,db.y);
}

fn weighted_line(points: [(f64, f64); 2], weights: [f64; 2], [a, b]: [f64; 2]) -> NurbsCurve {
    NurbsCurve::new(1, vec![a,a,b,b],
        points.into_iter().zip(weights).map(|((x,y),w)| ControlPoint::new(v(x,y),w)).collect(), false).unwrap()
}

#[test]
fn match_g1_average_degree_elevation_keeps_the_original_weighted_line_before_editing() {
    for weights in [[1., 1.], [1., 3.], [2., 4.]] {
        let old = weighted_line([(0.,0.), (2.,0.)], weights, [2.,4.]);
        let new = match_g1_independent_handles(old.clone()).unwrap();
        assert_eq!(new.degree, 2);
        assert_eq!(new.knots, [2.,2.,2.,4.,4.,4.]);
        assert_eq!(new.control_points[0].weight, weights[0]);
        assert_eq!(new.control_points[1].weight, (weights[0] + weights[1]) * 0.5);
        assert_eq!(new.control_points[2].weight, weights[1]);
        for i in 0..=32 {
            let u = 2. + f64::from(i) / 16.;
            assert!(new.evaluate(u).distance(old.evaluate(u)) < 1e-13);
        }
    }
}

#[test]
fn match_g1_average_two_pole_source_target_or_both_preserve_the_opposite_ends() {
    let source_line = weighted_line([(0.,0.), (2.,0.)], [1., 3.], [2., 4.]);
    let target_line = weighted_line([(4.,2.), (4.,4.)], [2., 4.], [-1., 3.]);
    let source_polyline = NurbsCurve::new(1, vec![2.,2.,3.,4.,4.],
        vec![ControlPoint::new(v(0.,0.),1.), ControlPoint::new(v(1.,0.),2.), ControlPoint::new(v(2.,0.),3.)],
        false).unwrap();
    let target_arc = parabola([(4.,2.), (4.,3.), (6.,4.)], [1., 3., 1.], [-1., 3.]);
    for (a,b) in [(&source_line,&target_arc), (&source_polyline,&target_line), (&source_line,&target_line)] {
        for reverse_a in [false,true] {
            for reverse_b in [false,true] {
                let a = if reverse_a {a.reverse()} else {a.clone()};
                let b = if reverse_b {b.reverse()} else {b.clone()};
                let (sa, tb) = match_curve(&entity(a.clone()), &entity(b.clone()), 1, true).unwrap();
                let (Curve3D::NurbsCurve { curve: sa }, Some(Curve3D::NurbsCurve { curve: tb })) = (sa, tb)
                    else { panic!("expected both native curves"); };
                let au = if reverse_a {a.domain().0} else {a.domain().1};
                let bu = if reverse_b {b.domain().1} else {b.domain().0};
                assert!(sa.evaluate(au).distance(v(3.,1.)) < 1e-13);
                assert!(tb.evaluate(bu).distance(v(3.,1.)) < 1e-13);
                let da = match_regular_direction(sa.derivative(au) * if reverse_a {-1.} else {1.}).unwrap();
                let db = match_regular_direction(tb.derivative(bu) * if reverse_b {-1.} else {1.}).unwrap();
                assert!(da.dot(db) > 0. && da.cross(db).length() < 1e-13);
                for (old,new,near_at_end) in [(&a,&sa,!reverse_a),(&b,&tb,reverse_b)] {
                    let far = |c: &NurbsCurve| if near_at_end {0} else {c.control_points.len()-1};
                    assert_eq!(old.control_points[far(old)].pos, new.control_points[far(new)].pos);
                    assert_eq!(old.control_points[far(old)].weight, new.control_points[far(new)].weight);
                    assert_eq!(old.domain(),new.domain());
                    if old.degree == 1 && old.num_control_points()==2 {
                        assert_eq!(new.degree,2);
                        assert_eq!(new.num_control_points(),3);
                    } else if old.degree == 1 {
                        assert!(new.degree==1 || new.degree==2);
                        let (lo,hi)=old.domain();
                        for i in 0..=16 {
                            let delta=(hi-lo)*f64::from(i)/32.;
                            let u=if near_at_end {lo+delta}else{hi-delta};
                            assert!(new.evaluate(u).distance(old.evaluate(u))<1e-13);
                        }
                    } else {
                        assert_eq!(old.degree,new.degree);
                        assert_eq!(old.knots,new.knots);
                        assert_eq!(old.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),
                                   new.control_points.iter().map(|p|p.weight).collect::<Vec<_>>());
                    }
                }
            }
        }
    }
}

#[test]
fn open_unclamped_match_g0_g1_keeps_the_real_boundary_and_far_end_in_one_native_edit() {
    use crate::brep::v2::{command::{KernelCommandV2, KernelOutputV2}, session::KernelSessionV2};
    let unclamped = |rows: [(f64, f64, f64); 4]| NurbsCurve::new(3, (-3..=4).map(f64::from).collect(),
        rows.map(|(x,y,w)|ControlPoint::new(v(x,y),w)).to_vec(), false).unwrap();
    let source=unclamped([(-4.,1.,2.),(-3.,0.,1.),(-2.,0.,3.),(-1.,0.,2.)]);
    let target=unclamped([(0.,0.,1.),(1.,1.,2.),(2.,2.,1.),(3.,1.,3.)]);
    let at = |c:&NurbsCurve,end|if end{c.domain().1}else{c.domain().0};
    let inward = |c:&NurbsCurve,end| {
        let d=c.derivative(at(c,end));
        (if end{-d}else{d})*(1./d.length())
    };
    let wire = |id:&str,c:&NurbsCurve| KernelCommandV2::NurbsCurve{
        id:EntityIdV2(id.into()),degree:c.degree,knots:c.knots.clone(),closed:false,
        controls:c.control_points.iter().map(|cp|[cp.pos.x,cp.pos.y,cp.pos.z,cp.weight]).collect(),
    };
    for continuity in [0,1] {
        for average in [false,true] {
            for reverse_a in [false,true] {
                for reverse_b in [false,true] {
                    let a=if reverse_a{source.reverse()}else{source.clone()};
                    let b=if reverse_b{target.reverse()}else{target.clone()};
                    let (ae,be)=(!reverse_a,reverse_b);
                    let (pa,pb)=(a.evaluate(at(&a,ae)),b.evaluate(at(&b,be)));
                    let meet=if average{(pa+pb)*0.5}else{pb};
                    let mut s=KernelSessionV2::new("unclamped-open-g0-g1").unwrap();
                    s.execute(wire("a",&a)).unwrap();s.execute(wire("b",&b)).unwrap();
                    let input_ids=[EntityIdV2("a".into()),EntityIdV2("b".into())];
                    let inputs=input_ids.each_ref().map(|id|s.entity(id).unwrap().clone());
                    let old=s.export_checkpoint_json().unwrap();
                    let command=serde_json::from_value::<KernelCommandV2>(serde_json::json!({
                        "type":"extra_curve_op","output_prefix":"fit","op":{
                            "op":"match_curve","source":"a","target":"b",
                            "continuity":continuity,"average":average,"delete_input":false
                        }
                    })).unwrap();
                    let staged=s.execute(KernelCommandV2::Preview{
                        owner:"open-end-match".into(),base_revision:2,edit:Box::new(command),
                    }).unwrap();
                    let KernelOutputV2::Preview {lease,change}=staged.output else{panic!("native Match preview");};
                    assert_eq!(change.upserted.len(),if average{2}else{1});
                    let peek=|id:&str| {
                        let crate::brep::v2::command::KernelEntityV2::Curve{
                            curve:Curve3D::NurbsCurve{curve},..
                        }=s.preview_entity(&lease,&EntityIdV2(id.into())).unwrap().unwrap()
                        else{panic!("native NURBS boundary");};
                        curve.clone()
                    };
                    let aa=peek("fit_1");
                    let bb=if average{peek("fit_2")}else{b.clone()};
                    assert!(aa.evaluate(at(&aa,ae)).distance(meet)<1e-13);
                    assert!(bb.evaluate(at(&bb,be)).distance(meet)<1e-13);
                    for (old,new,end,changed) in [(&a,&aa,ae,true),(&b,&bb,be,average)] {
                        assert_eq!(old.domain(),new.domain());
                        assert!(old.evaluate(at(old,!end)).distance(new.evaluate(at(new,!end)))<1e-13);
                        let clamped=super::super::nurbs_endpoint_clamp::clamp_curve_ends(old).unwrap();
                        if changed {
                            assert_eq!(new.knots,clamped.knots);
                            assert_eq!(new.control_points.len(),clamped.control_points.len());
                            assert!(new.control_points.iter().zip(&clamped.control_points).all(|(x,y)|x.weight==y.weight));
                        }
                    }
                    if continuity==1 {
                        let (u,v)=(inward(&aa,ae),inward(&bb,be));
                        assert!(u.dot(v)<0.&&u.cross(v).length()<1e-13);
                        assert!(inward(&b,be).distance(v)<1e-13);
                    }
                    assert_eq!(s.export_checkpoint_json().unwrap(),old);
                    s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
                    assert_eq!(s.revision(),3);
                    assert!(input_ids.iter().zip(inputs.iter()).all(|(id,old)|s.entity(id)==Some(old)));
                    let mut cold=KernelSessionV2::import_checkpoint_json(
                        "match-open-g0-g1-cold",&s.export_checkpoint_json().unwrap(),
                    ).unwrap();
                    cold.execute(KernelCommandV2::Undo{}).unwrap();
                    assert!(cold.entity(&EntityIdV2("fit_1".into())).is_none());
                    cold.execute(KernelCommandV2::Redo{}).unwrap();
                    assert!(cold.entity(&EntityIdV2("fit_1".into())).is_some());
                }
            }
        }
    }
}

#[test]
fn open_match_tied_endpoints_choose_one_nearest_pair_instead_of_combining_ties() {
    let a=NurbsCurve::line(v(0.,0.),v(10.,0.));
    let b=NurbsCurve::line(v(0.,1.),v(10.,1.));
    for average in [false,true] {
        let (aa,bb)=match_curve(&entity(a.clone()),&entity(b.clone()),0,average).unwrap();
        let Curve3D::NurbsCurve {curve:aa}=aa else{panic!("native line");};
        let mid=if average{0.5}else{1.};
        assert_eq!(aa.start_point(),v(0.,0.));
        assert_eq!(aa.end_point(),v(10.,mid));
        if average {
            let Some(Curve3D::NurbsCurve {curve:bb})=bb else{panic!("native averaged target");};
            assert_eq!(bb.start_point(),v(0.,1.));
            assert_eq!(bb.end_point(),aa.end_point());
        } else {assert!(bb.is_none());}
    }
}

#[test]
fn open_match_g1_without_average_uses_the_target_inward_direction_not_the_source_end_label() {
    let a=weighted_line([(0.,0.),(-3.,0.)],[2.,3.],[2.,4.]);
    // The valid stationary endpoint has zero parameter speed but a
    // one-sided +X tangent (its geometric locus is a straight segment).
    let b=parabola([(0.,0.),(0.,0.),(3.,0.)],[1.;3],[0.,1.]);
    for reverse in [false,true] {
        let a=if reverse{a.reverse()}else{a.clone()};
        let (aa,bb)=match_curve(&entity(a.clone()),&entity(b.clone()),1,false).unwrap();
        assert!(bb.is_none());
        let Curve3D::NurbsCurve{curve:aa}=aa else{panic!("native matched source");};
        let (chosen,far)=if reverse{(aa.domain().1,aa.domain().0)}else{(aa.domain().0,aa.domain().1)};
        let inward=aa.derivative(chosen)*if reverse{-1.}else{1.};
        assert!(inward.x<0. && inward.y==0.);
        assert_eq!(aa.evaluate(chosen),v(0.,0.));
        assert_eq!(aa.evaluate(far),v(-3.,0.));
        assert_eq!(aa.domain(),a.domain());
        assert_eq!(aa.control_points.first().unwrap().weight,a.control_points.first().unwrap().weight);
        assert_eq!(aa.control_points.last().unwrap().weight,a.control_points.last().unwrap().weight);
    }
}

#[test]
fn open_match_g1_changes_only_the_end_span_of_each_weighted_degree_one_chain() {
    let bent = |points:[(f64,f64,f64);3]|NurbsCurve::new(1,vec![0.,0.,0.5,1.,1.],
        points.map(|(x,y,w)|ControlPoint::new(v(x,y),w)).to_vec(),false).unwrap();
    let a=bent([(-2.,0.,1.),(0.,0.,1.),(0.,2.,3.)]);
    let b=bent([(0.5,2.,3.),(2.,2.,2.),(2.,5.,1.)]);
    for average in [false,true] {
        let (aa,bb)=match_curve(&entity(a.clone()),&entity(b.clone()),1,average).unwrap();
        let Curve3D::NurbsCurve{curve:aa}=aa else{panic!("native matched curve");};
        let bb=match bb {
            Some(Curve3D::NurbsCurve{curve}) if average=>curve,
            None if !average=>b.clone(),
            _=>panic!("unexpected target write"),
        };
        assert_eq!(aa.knots,[0.,0.,0.,0.5,0.5,1.,1.,1.]);
        assert_eq!(aa.control_points[2],a.control_points[1]);
        assert!(aa.derivative(0.).distance(a.derivative(0.))<1e-13);
        if average {
            assert_eq!(bb.control_points[2],b.control_points[1]);
            assert!(bb.derivative(1.).distance(b.derivative(1.))<1e-13);
        }
        assert_eq!(aa.end_point(),bb.start_point());
        assert!(aa.derivative(1.).x>0. && bb.derivative(0.).x>0.);
        for i in 0..=32 {
            let u=f64::from(i)/64.;
            assert!(aa.evaluate(u).distance(a.evaluate(u))<1e-13);
            assert!(bb.evaluate(1.-u).distance(b.evaluate(1.-u))<1e-13);
        }
    }
}

#[test]
fn match_g1_elevation_does_not_bridge_an_open_degree_one_break() {
    let a=NurbsCurve::new(1,vec![0.,0.,0.5,0.5,1.,1.],
        [(-3.,0.,1.),(-1.,0.,2.),(0.,1.,3.),(0.,3.,4.)]
            .map(|(x,y,w)|ControlPoint::new(v(x,y),w)).to_vec(),false).unwrap();
    let elevated=match_g1_independent_handles(a.clone()).unwrap();
    assert_eq!(elevated.knots,[0.,0.,0.,0.5,0.5,0.5,1.,1.,1.]);
    for i in 0..=32 {
        let u=f64::from(i)/32.;
        assert!(elevated.evaluate(u).distance(a.evaluate(u))<1e-13);
    }
    assert_eq!(&elevated.control_points[2..=3],&a.control_points[1..=2]);
}

#[test]
fn match_g1_without_average_uses_a_representable_handle_at_a_far_origin() {
    let cubic=|points:[(f64,f64);4]|NurbsCurve::new(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
        points.map(|(x,y)|ControlPoint::unweighted(v(x,y))).to_vec(),false).unwrap();
    let x=1e16;
    let a=cubic([(x,-3.),(x,-2.),(x,-0.125),(x,0.)]);
    let b=cubic([(x,0.),(x+2.,1.),(x+4.,2.),(x+6.,3.)]);
    for reverse in [false,true] {
        let a=if reverse{a.reverse()}else{a.clone()};
        let (updated,target)=match_curve(&entity(a.clone()),&entity(b.clone()),1,false).unwrap();
        let Curve3D::NurbsCurve {curve:aa}=updated else{panic!("native matching cubic");};
        assert!(target.is_none());
        let (near,far)=if reverse{(0,3)}else{(3,0)};
        assert_eq!(aa.control_points[near],b.control_points[0]);
        assert_eq!(aa.control_points[far],a.control_points[far]);
        let read_jet=|mut c:NurbsCurve,at_end:bool|{
            // Evaluate the quotient derivative after translating the
            // already-stored poles, not an unrounded proposed handle.
            for pole in &mut c.control_points {pole.pos=pole.pos-v(x,0.);}
            let d=c.derivative(if at_end{1.}else{0.});
            if at_end{-d}else{d}
        };
        let (u,v)=(read_jet(aa,!reverse),read_jet(b.clone(),false));
        assert_eq!(u.cross(v),Vec3::zero());
        assert!(u.dot(v)<0.);
    }
}

#[test]
fn match_g1_preserves_an_already_aligned_far_origin_polyline_without_a_native_write() {
    use crate::brep::v2::{command::{KernelCommandV2,KernelOutputV2},session::KernelSessionV2};
    let origin=1e16;
    let a=NurbsCurve::new(1,vec![0.,0.,0.5,1.,1.],
        [v(origin,0.),v(origin+2.,1.),v(origin+2.,3.)].map(ControlPoint::unweighted).to_vec(),false).unwrap();
    let b=NurbsCurve::line(v(origin+2.,3.),v(origin+2.,5.));
    let (source,target)=(entity(a.clone()),entity(b.clone()));
    for average in [false,true] {
        let (unchanged,other)=match_curve(&source,&target,1,average).unwrap();
        assert_eq!(unchanged,source);
        assert_eq!(other,average.then(||target.clone()));
    }
    let mut s=KernelSessionV2::new("match-already-aligned").unwrap();
    for (id,curve) in [("a",a),("b",b)] {
        s.execute(KernelCommandV2::NurbsCurve{id:EntityIdV2(id.into()),degree:curve.degree,
            knots:curve.knots,closed:false,controls:curve.control_points.iter()
                .map(|p|[p.pos.x,p.pos.y,p.pos.z,p.weight]).collect()}).unwrap();
    }
    let before=s.export_checkpoint_json().unwrap();
    let make=||serde_json::from_value::<KernelCommandV2>(serde_json::json!({
        "type":"extra_curve_op","output_prefix":"fit","op":{"op":"match_curve",
            "source":"a","target":"b","continuity":1,"average":true,"delete_input":true}
    })).unwrap();
    assert!(s.execute(KernelCommandV2::Preview{owner:"aligned".into(),base_revision:2,
        edit:Box::new(make())}).is_err());
    assert!(matches!(s.execute(make()).unwrap().output,KernelOutputV2::Unchanged));
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
}

#[test]
fn match_g1_falls_back_to_an_exact_local_knot_when_raising_a_remote_pole_would_round() {
    let x=1e16;
    let a=NurbsCurve::new(1,vec![0.,0.,0.5,1.,1.],
        [v(x,0.),v(x+2.,1.),v(x+2.,3.)].map(ControlPoint::unweighted).to_vec(),false).unwrap();
    let b=NurbsCurve::line(v(x+2.,3.),v(x+4.,4.));
    let (fitted,target)=match_curve(&entity(a.clone()),&entity(b.clone()),1,true).unwrap();
    let Curve3D::NurbsCurve {curve:fitted}=fitted else{panic!("native fitted rail");};
    assert_eq!(target,Some(entity(b)));
    assert_eq!(fitted.degree,1);
    assert_eq!(fitted.knots,[0.,0.,0.5,0.75,1.,1.]);
    assert_eq!(&fitted.control_points[..2],&a.control_points[..2]);
    assert_eq!(fitted.control_points.last(),a.control_points.last());
    let origin=v(x,0.);
    let local=|mut c:NurbsCurve|{
        for pole in &mut c.control_points{pole.pos=pole.pos-origin;}
        c
    };
    let old=local(a);
    let got=local(fitted);
    for i in 0..=32{
        let u=f64::from(i)/64.;
        assert_eq!(got.evaluate(u),old.evaluate(u));
    }
    let d=got.derivative(1.);
    assert_eq!(d.cross(v(2.,1.)),Vec3::zero());
    assert!(d.dot(v(2.,1.))>0.);
}

#[test]
fn match_g1_average_uses_both_actual_stored_directions_at_a_far_moved_joint() {
    let x=1e16;
    let cubic=|points:[(f64,f64);4]|NurbsCurve::new(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
        points.map(|(x,y)|ControlPoint::unweighted(v(x,y))).to_vec(),false).unwrap();
    let a=cubic([(x,-3.),(x,-2.),(x,-0.125),(x,0.)]);
    let b=cubic([(x+4.,2.),(x+6.,3.),(x+8.,4.),(x+10.,5.)]);
    let (aa,bb)=match_curve(&entity(a.clone()),&entity(b.clone()),1,true).unwrap();
    let (Curve3D::NurbsCurve{curve:aa},Some(Curve3D::NurbsCurve{curve:bb}))=(aa,bb)
        else{panic!("two native curves");};
    assert_eq!(aa.control_points[3].pos,v(x+2.,1.));
    assert_eq!(bb.control_points[0],aa.control_points[3]);
    assert_eq!(aa.control_points[0],a.control_points[0]);
    assert_eq!(bb.control_points[3],b.control_points[3]);
    let direction=|mut c:NurbsCurve,u:f64|{
        for pole in &mut c.control_points{pole.pos=pole.pos-v(x,0.);}
        c.derivative(u)
    };
    let (da,db,ref_b)=(direction(aa,1.),direction(bb,0.),direction(b,0.));
    assert_eq!(db,ref_b);
    assert_eq!(da.cross(db),Vec3::zero());
    assert!(da.dot(db)>0.);
}

#[test]
fn match_g1_average_keeps_weighted_target_parameter_speed_after_exact_elevation() {
    let a=NurbsCurve::line(v(-4.,0.),v(0.,0.));
    let b=weighted_line([(2.,0.),(6.,0.)],[1.,3.],[0.,1.]);
    for reverse in [false,true] {
        let b=if reverse{b.reverse()}else{b.clone()};
        let (fitted,target)=match_curve(&entity(a.clone()),&entity(b.clone()),1,true).unwrap();
        let (Curve3D::NurbsCurve{curve:fitted},Some(Curve3D::NurbsCurve{curve:target}))=(fitted,target)
            else{panic!("native averaged weighted Match");};
        let u=if reverse{1.}else{0.};
        assert_eq!(target.degree,2);
        let ordered=if reverse{[6.,4.,1.]}else{[1.,4.,6.]};
        let weights=if reverse{[3.,2.,1.]}else{[1.,2.,3.]};
        assert!(target.control_points.iter().zip(ordered.into_iter().zip(weights))
            .all(|(actual,(x,w))|actual.pos==v(x,0.)&&actual.weight==w));
        assert_eq!(target.evaluate(u),fitted.end_point());
        assert_eq!(target.derivative(u),if reverse{v(-12.,0.)}else{v(12.,0.)});
        assert_eq!(target.derivative(u),b.derivative(u));
        assert_eq!(target.evaluate(1.-u),b.evaluate(1.-u));
    }
}

#[test]
fn match_g1_average_keeps_a_large_native_chain_within_the_control_record_budget() {
    use crate::brep::v2::{command::{KernelCommandV2,KernelEntityV2,KernelOutputV2},session::KernelSessionV2};
    let count=33_000;
    let controls=(0..count).map(|i|[f64::from(i),0.,0.,1.]).collect::<Vec<_>>();
    let last=f64::from(count-1);
    let knots=std::iter::once(0.).chain((0..count).map(f64::from)).chain(std::iter::once(last)).collect();
    let mut s=KernelSessionV2::new("match-big-local-handle").unwrap();
    let a=EntityIdV2("a".into());
    let b=EntityIdV2("b".into());
    s.execute(KernelCommandV2::NurbsCurve{id:a.clone(),degree:1,knots,controls,closed:false}).unwrap();
    s.execute(KernelCommandV2::Line{id:b,start:v(last+1.,1.),end:v(last+5.,1.)}).unwrap();
    let cmd=serde_json::from_value::<KernelCommandV2>(serde_json::json!({
        "type":"extra_curve_op","output_prefix":"fit","op":{"op":"match_curve","source":"a","target":"b",
            "continuity":1,"average":true,"delete_input":false}
    })).unwrap();
    let KernelOutputV2::Preview{lease,change}=s.execute(KernelCommandV2::Preview{
        owner:"big-local-handle".into(),base_revision:2,edit:Box::new(cmd),
    }).unwrap().output else{panic!("native preview");};
    assert_eq!(change.upserted.len(),2);
    let fit=EntityIdV2("fit_1".into());
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve:old},..})=s.entity(&a)
        else{panic!("unchanged source chain");};
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve:out},..})=s.preview_entity(&lease,&fit).unwrap()
        else{panic!("native rail with an independent local handle");};
    assert_eq!(out.degree,1);
    assert_eq!(out.control_points.len(),count as usize+1);
    assert_eq!(out.domain(),old.domain());
    assert_eq!(&out.control_points[..count as usize-1],&old.control_points[..count as usize-1]);
    assert_eq!(&out.knots[..count as usize],&old.knots[..count as usize]);
    assert_eq!(out.control_points[count as usize-1].pos,v(last,0.5));
    assert_eq!(out.end_point(),v(last+0.5,0.5));
    assert_eq!(s.execute(KernelCommandV2::CommitPreview{lease}).unwrap().revision,3);
}
