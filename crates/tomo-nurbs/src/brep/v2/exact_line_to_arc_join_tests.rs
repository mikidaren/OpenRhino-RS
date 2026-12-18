use super::{exact_line_to_arc_join, ProfileSegment};
use std::f64::consts::PI;

fn arriving_at(end: [f64; 2]) -> ProfileSegment {
    ProfileSegment::Line {
        start: [end[0], 10.],
        end,
    }
}

fn start_arc(center: [f64; 2], radius: f64, start_angle: f64) -> ProfileSegment {
    ProfileSegment::Arc {
        center,
        radius,
        start_angle,
        sweep_angle: PI,
    }
}

#[test]
fn exact_line_to_arc_join_only_reuses_the_analytically_equal_authored_endpoint() {
    let exact = [-2., 0.];
    let line = arriving_at(exact);
    let cardinal = start_arc([0., 0.], 2., PI);
    // For the capsule's south/west join the generic trig endpoint has a
    // nonzero sine residual. The cardinal identity gives the authored point.
    assert_eq!(exact_line_to_arc_join(line, cardinal), Some(exact));

    let one_angle_ulp = start_arc([0., 0.], 2., PI.next_up());
    assert_eq!(exact_line_to_arc_join(line, one_angle_ulp), None);
    assert_eq!(exact_line_to_arc_join(cardinal, line), None);
    let quarter = ProfileSegment::Arc {
        center: [0., 0.],
        radius: 2.,
        start_angle: PI,
        sweep_angle: PI / 2.,
    };
    assert_eq!(exact_line_to_arc_join(line, quarter), None);

    for center_radius in [(3., 1.0_f64.next_down()), (1.0_f64.next_down(), 2.)] {
        let (cx, radius) = center_radius;
        let rounded = if cx == 3. { 2. } else { -1. };
        // The f64 sum accidentally matches the line, but the exact real
        // differences are 2 + 2^-53 and -1 - 2^-53, respectively.
        assert_eq!(cx - radius, rounded);
        assert_eq!(
            exact_line_to_arc_join(arriving_at([rounded, 0.]), start_arc([cx, 0.], radius, PI)),
            None,
        );
    }

    // Independently authored, nonzero offset smaller than the part's normal
    // model tolerance is not a proof of exact incidence in either coordinate.
    for displaced in [[exact[0].next_up(), 0.], [-2., 2_f64.powi(-40)]] {
        assert_eq!(
            exact_line_to_arc_join(arriving_at(displaced), cardinal),
            None
        );
    }
}
