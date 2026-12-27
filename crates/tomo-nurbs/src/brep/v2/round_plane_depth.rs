//! Compensated point-to-plane normal coordinate for a rigid Round Offset chart.
//! Keeps the low parts of world subtraction and products until cancellation.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let hi = a + b;
    let part = hi - a;
    let lo = (a - (hi - part)) + (b - part);
    (hi, lo)
}

pub(super) fn point_plane_depth(point: [f64; 3], origin: [f64; 3], normal: [f64; 3]) -> Option<f64> {
    // Three differences, two terms each, two product terms apiece. Grow the
    // expansion in increasing significance so even large cancelling products
    // retain the actual represented plane depth.
    let mut terms = [0.; 12];
    let mut count = 0;
    for i in 0..3 {
        let (hi, lo) = two_sum(point[i], -origin[i]);
        for component in [lo, hi] {
            let product = component * normal[i];
            for mut x in [component.mul_add(normal[i], -product), product] {
                if !x.is_finite() {return None;}
                if x == 0. {continue;}
                let mut write = 0;
                for read in 0..count {
                    let (sum, residual) = two_sum(x, terms[read]);
                    if !sum.is_finite() {return None;}
                    if residual != 0. {
                        terms[write] = residual;
                        write += 1;
                    }
                    x = sum;
                }
                if x != 0. {
                    terms[write] = x;
                    write += 1;
                }
                count = write;
            }
        }
    }
    Some(terms[..count].iter().sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_tilted_chart_keeps_stored_plane_depth_and_real_misses_separate() {
        let normal = [-0.6, 0., 0.8];
        let origin = [858993459.2, 1073741824., 644245101.4];
        let point = [-3.2, 0., 4.6];
        let naive: f64 = (0..3).map(|i| (point[i] - origin[i]) * normal[i]).sum();
        assert!(naive.abs() > 1e-9, "{naive:?}");
        let depth = point_plane_depth(point, origin, normal).unwrap();
        assert_eq!(depth, -3.552713678800501e-16);
        // Deliberately retain the same remote origin and normal. Moving the
        // source out of plane must still be rejected at the existing tolerance.
        let miss = [-3.2, 0., 4.6 + 2e-8];
        assert!(point_plane_depth(miss, origin, normal).unwrap() > 1e-9);
    }

    #[test]
    fn signed_axial_depth_and_zero_are_unchanged() {
        assert_eq!(point_plane_depth([11., 14., 6.], [10., 10., 7.], [0., 0., 1.]), Some(-1.));
        assert_eq!(point_plane_depth([11., 14., 7.], [10., 10., 7.], [0., 0., 1.]), Some(0.));
    }
}
