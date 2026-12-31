use super::*;
use tomo_geom::Plane;

pub(super) fn nodes() -> Vec<NodeSpec> {
    use PinType::{Bool, Curve, CurveList, Float, Plane as PlanePin};
    let chart = || Some(PinValue::Plane(Plane::xy()));
    vec![
        spec("curve.join_native", "Join Native Curves", NodeCategory::Curve, true,
            "Join ordered native curve pieces in the input plane. Optional reversal preserves exact endpoints; genuine gaps are not snapped. Close the result only when the ordered endpoints meet.",
            vec![input("curves", CurveList, empty_curve_list()), input("plane", PlanePin, chart()),
                input("closed", Bool, Some(PinValue::Bool(false))), input("allow_reverse", Bool, Some(PinValue::Bool(true))),
                input("tolerance", Float, f(1e-9))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.offset_native", "Offset Native Curve", NodeCategory::Curve, true,
            "Offset native curves in the chosen plane using the signed left-side distance. Positive distance shrinks a circle oriented with the plane. Preserves analytic line, circle or arc when certified by the native kernel.",
            vec![input("curve", Curve, empty_curve()), input("plane", PlanePin, chart()), input("distance", Float, f(1.))],
            vec![output("curve", Curve, empty_curve())]),
    ]
}
