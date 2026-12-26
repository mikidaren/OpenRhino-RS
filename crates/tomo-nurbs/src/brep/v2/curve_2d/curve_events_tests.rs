use super::*;
use std::f64::consts::{FRAC_PI_2, PI};
const F: CurveSense2D = CurveSense2D::Forward;
const B: CurveSense2D = CurveSense2D::Reversed;
fn disc(center: Point2, radius: f64) -> Curve2D { Curve2D::Circle { center, radius, sense: F } }
fn line(start: Point2, end: Point2) -> Curve2D { Curve2D::Line { start, end } }
fn points(a: Curve2D, b: Curve2D) -> Vec<Intersection> {
    let PairEvents::Points(events) = intersect_curves(a,b).unwrap() else { panic!("expected point events") };
    events
}

#[test]
fn intersecting_discs_keep_exact_circle_support_after_splits() {
    let a = disc([0.,0.], 5.);
    let b = disc([6.,0.], 5.);
    let events = points(a,b);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].point,[3.,4.]);
    assert_eq!(events[1].point,[3.,-4.]);
    assert!(events.iter().all(|e| !e.tangent && e.at_endpoint == [false,false]));
    for (side, curve) in [a,b].into_iter().enumerate() {
        let splits = split_spans(curve, &events.iter().map(|e| e.parameters[side]).collect::<Vec<_>>()).unwrap();
        assert_eq!(splits.len(),3);
        assert_eq!(splits[0].interval[0],0.);
        assert_eq!(splits[2].interval[1],TAU);
        for span in splits {
            assert!(matches!(span.curve, Curve2D::Arc { center, radius:5., sense:F, min,max }
                if circle(curve).unwrap().0 == center && span.interval == [min,max]));
        }
    }
}

#[test]
fn oblique_line_tangent_to_circle_is_one_event_not_a_crossing() {
    let a = line([-5.,10.],[11.,-2.]);
    let b = disc([0.,0.],5.);
    let e = points(a,b);
    assert_eq!(e.len(),1);
    assert!(e[0].tangent);
    assert!(distance(e[0].point,[3.,4.]) <= TOL);
    assert_eq!(e[0].parameters[0], 0.5);
    let reverse = points(b,a);
    assert_eq!(reverse[0].parameters,[e[0].parameters[1],0.5]);
}

#[test]
fn trimmed_arc_filters_outside_roots_and_keeps_shared_endpoint() {
    let arc = Curve2D::Arc { center:[0.,0.], radius:5., min:0.,max:FRAC_PI_2, sense:B };
    let e = points(arc,line([3.,-6.],[3.,6.]));
    assert_eq!(e.len(),1);
    assert!(distance(e[0].point,[3.,4.]) <= TOL);
    let spans = split_spans(arc,&[e[0].parameters[0]]).unwrap();
    assert_eq!(spans[0].interval,[e[0].parameters[0],FRAC_PI_2]);
    assert_eq!(spans[1].interval,[0.,e[0].parameters[0]]);
    let contact = points(arc,line([5.,0.],[8.,3.]));
    assert_eq!(contact.len(),1);
    assert_eq!(contact[0].point, [5.,0.]);
    assert_eq!(contact[0].at_endpoint,[true,true]);
    assert!(!contact[0].tangent);
}

#[test]
fn circular_tangency_and_same_support_are_explicit() {
    let a=disc([0.,0.],2.);
    let contact=points(a,disc([4.,0.],2.));
    assert_eq!(contact.len(),1);
    assert!(contact[0].tangent);
    assert_eq!(contact[0].parameters,[0.,PI]);
    assert_eq!(intersect_curves(a,a).unwrap(),PairEvents::SharedSupport);
}

#[test]
fn rounded_circle_distance_does_not_invent_contact() {
    assert!(points(disc([0.,0.],1.),disc([2.,1e-9],1.)).is_empty());
}
