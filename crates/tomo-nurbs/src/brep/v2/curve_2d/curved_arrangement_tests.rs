use super::*;
use std::f64::consts::PI;

fn circle(center: Point2, radius: f64) -> Curve2D { Curve2D::Circle{center,radius,sense:F} }
fn line(start: Point2, end: Point2) -> Curve2D { Curve2D::Line{start,end} }
fn near(a: f64,b: f64) { assert!((a-b).abs() < 1e-9, "{a} != {b}"); }

#[test]
fn intersecting_circle_faces_and_combined_boundary_are_analytic() {
    let a=arrange_curves(&[circle([0.,0.],5.),circle([6.,0.],5.)]).unwrap();
    assert_eq!(a.regions.len(),3);
    let left=a.region_at([0.,0.]).unwrap().unwrap();
    let middle=a.region_at([3.,0.]).unwrap().unwrap();
    let right=a.region_at([6.,0.]).unwrap().unwrap();
    assert_eq!(a.region_at([3.,4.]).unwrap(),None);
    let area=50.*(0.6_f64.acos())-24.;
    near(a.regions[middle].area().unwrap(),area);
    let all=BTreeSet::from([left,middle,right]);
    let union=a.selected(&all,true).unwrap();
    assert_eq!(union.len(),1);
    near(union[0].area().unwrap(),50.*PI-area);
    assert!(union[0].outer.iter().all(|e| matches!(e.curve,Curve2D::Arc{radius:5.,..})));
    let ring=&union[0].outer;
    for (a,b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        assert!(norm(delta(endpoints(a.curve).unwrap()[1],endpoints(b.curve).unwrap()[0]))<=TOL);
    }
    assert_eq!(a.selected(&all,false).unwrap().len(),3);
    assert_eq!(union[0].outer.iter().map(|s|s.source).collect::<BTreeSet<_>>(),BTreeSet::from([0,1]));
}

#[test]
fn open_semicircle_and_line_close_one_exact_boundary() {
    let arc=Curve2D::Arc{center:[0.,0.],radius:3.,min:0.,max:PI,sense:F};
    let a=arrange_curves(&[arc,line([-3.,0.],[3.,0.])]).unwrap();
    assert_eq!(a.regions.len(),1);
    near(a.regions[0].area().unwrap(),4.5*PI);
    assert_eq!(a.region_at([0.,1.]).unwrap(),Some(0));
    assert_eq!(a.region_at([0.,-1.]).unwrap(),None);
    assert_eq!(a.regions[0].outer.len(),2);
    assert!(a.regions[0].outer.iter().any(|s|s.curve==arc && s.parameters==[0.,PI]));
}

#[test]
fn touching_circles_and_tangent_line_do_not_fabricate_a_face() {
    let a=arrange_curves(&[circle([0.,0.],2.),circle([4.,0.],2.),line([-3.,2.],[1.,2.])]).unwrap();
    assert_eq!(a.regions.len(),2);
    for r in &a.regions { near(r.area().unwrap(),4.*PI); }
    let ids=BTreeSet::from([0,1]);
    let union=a.selected(&ids,true).unwrap();
    assert_eq!(union.len(),2);
    assert!(union.iter().flat_map(|r|&r.outer).all(|s|s.source!=2));
}

#[test]
fn line_touching_both_circles_closes_a_real_third_cell() {
    let a=arrange_curves(&[circle([0.,0.],2.),circle([4.,0.],2.),line([-3.,2.],[7.,2.])]).unwrap();
    assert_eq!(a.regions.len(),3);
    let pocket=a.region_at([2.,1.8]).unwrap().unwrap();
    near(a.regions[pocket].area().unwrap(),8.-2.*PI);
    assert!(a.regions[pocket].outer.iter().any(|s|s.source==2));
}

#[test]
fn rotated_tangent_cell_and_nested_hole_are_not_axis_dependent() {
    let w=|[x,y]: Point2| [10.+3.*x-4.*y,20.+4.*x+3.*y];
    let t=arrange_curves(&[circle(w([0.,0.]),10.),circle(w([4.,0.]),10.),line(w([-3.,2.]),w([7.,2.]))]).unwrap();
    assert_eq!(t.regions.len(),3);
    let pocket=t.region_at(w([2.,1.8])).unwrap().unwrap();
    near(t.regions[pocket].area().unwrap(),25.*(8.-2.*PI));

    let a=arrange_curves(&[circle(w([0.,0.]),15.),circle(w([0.,0.]),5.)]).unwrap();
    let rim=a.region_at(w([2.,0.])).unwrap().unwrap();
    assert_eq!(a.regions[rim].holes.len(),1);
    near(a.regions[rim].area().unwrap(),200.*PI);
    let all=a.selected(&BTreeSet::from([0,1]),true).unwrap();
    assert_eq!(all.len(),1);
    assert!(all[0].holes.is_empty());
    near(all[0].area().unwrap(),225.*PI);
}

#[test]
fn same_support_matching_phase_boundaries_close_without_welding() {
    let arc = |min,max| Curve2D::Arc {center:[0.,0.],radius:3.,min,max,sense:F};
    for (negative,positive) in [(-0.1_f64,0.1),(-1.,0.3)] {
        let wrapped=negative.rem_euclid(TAU);
        let pieces=[arc(wrapped,TAU),arc(0.,positive),arc(positive,wrapped)];
        let graph=arrange_curves(&pieces).unwrap();
        let chosen=graph.region_at([0.,0.]).unwrap().unwrap();
        near(graph.regions[chosen].area().unwrap(),9.*PI);
        assert_eq!(graph.regions[chosen].outer.len(),3);
        assert!(arrange_curves(&[pieces[0],pieces[1],arc(positive-0.01,wrapped)]).is_err());
    }
}

#[test]
fn analytic_boundary_parity_preserves_circle_hole_and_excludes_independent_overlapping_voids(){
    let mut curves=vec![line([0.,0.],[4.,0.]),line([4.,0.],[4.,3.]),line([4.,3.],[0.,3.]),line([0.,3.],[0.,0.])];
    curves.push(circle([1.5,1.5],0.5));
    let one=arrange_curves(&curves).unwrap().parity_regions(&[vec![0],vec![0],vec![0],vec![0],vec![1]],&[0],&[1]).unwrap();
    assert_eq!(one.len(),1);assert_eq!(one[0].holes.len(),1);near(one[0].area().unwrap(),12.-0.25*PI);
    curves.push(circle([2.,1.5],0.5));
    let both=arrange_curves(&curves).unwrap().parity_regions(&[vec![0],vec![0],vec![0],vec![0],vec![1],vec![2]],&[0],&[1,2]).unwrap();
    let overlap=0.5*(0.5_f64.acos())-0.125*3_f64.sqrt();
    // Independent expanded openings are unioned, not XOR-filled where they overlap.
    near(both.iter().map(|r|r.area().unwrap()).sum::<f64>(),12.-0.5*PI+overlap);
}
