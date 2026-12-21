//! Analytic room/island extraction for strictly separated or nested rectangles
//! and full circles. Ambiguous contact or crossing is not classified by sampling.
use super::*;

const OP: &str = "room_regions_2d";
const LIMIT: usize = 256;

fn disjoint(a: Shape, b: Shape) -> R<bool> {
    let ((p, q), (r, s)) = (a.bounds(OP)?, b.bounds(OP)?);
    if (0..2).any(|i| q[i] < r[i] || s[i] < p[i]) {
        return Ok(true);
    }
    if let (
        Shape::Disk {
            center: p,
            radius: r,
        },
        Shape::Disk {
            center: q,
            radius: s,
        },
    ) = (a, b)
    {
        return Ok(distance(p, q, OP)?.0 > square(sum(r, s, OP)?, OP)?.1);
    }
    Ok(false)
}
fn canonical(shape: Shape) -> Shape {
    let positive_zero = |p: Point2| p.map(|v| if v == 0. { 0. } else { v });
    match shape {
        Shape::Rect { lo, hi } => Shape::Rect {
            lo: positive_zero(lo),
            hi: positive_zero(hi),
        },
        Shape::Disk { center, radius } => Shape::Disk {
            center: positive_zero(center),
            radius,
        },
    }
}
fn less_shape(a: Shape, b: Shape) -> std::cmp::Ordering {
    let (al, ah) = a.bounds(OP).expect("validated support");
    let (bl, bh) = b.bounds(OP).expect("validated support");
    al[0]
        .total_cmp(&bl[0])
        .then(al[1].total_cmp(&bl[1]))
        .then(ah[0].total_cmp(&bh[0]))
        .then(ah[1].total_cmp(&bh[1]))
}
fn clockwise(shape: Shape) -> Vec<Curve2D> {
    // Reversing the canonical ring keeps the rectangular anchor unchanged.
    shape
        .ring()
        .into_iter()
        .rev()
        .map(Curve2D::reversed)
        .collect()
}

/// Classify closed ring containment by parity. Results and hole order are
/// canonical irrespective of input order and traversal direction. Each even
/// depth ring is an independent material island with its immediate odd depth
/// children as holes.
pub fn room_regions_2d(rings: &[Vec<Curve2D>]) -> R<Vec<CurveRegion2D>> {
    if rings.is_empty() || rings.len() > LIMIT {
        return Err(invalid("rings", "expected 1..=256 closed rings"));
    }
    let mut shapes = rings
        .iter()
        .map(|r| classify(r, OP).map(canonical))
        .collect::<R<Vec<_>>>()?;
    shapes.sort_by(|a, b| less_shape(*a, *b));
    let n = shapes.len();
    let mut within = vec![vec![false; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let ab = nested(shapes[i], shapes[j], OP)?;
            let ba = nested(shapes[j], shapes[i], OP)?;
            if ab && ba || (!ab && !ba && !disjoint(shapes[i], shapes[j])?) {
                return Err(deg(OP, "duplicate, touching or uncertified crossing rings"));
            }
            within[i][j] = ab;
            within[j][i] = ba;
        }
    }
    let depths: Vec<_> = within
        .iter()
        .map(|r| r.iter().filter(|x| **x).count())
        .collect();
    let mut regions = Vec::new();
    for i in 0..n {
        if depths[i] % 2 != 0 {
            continue;
        }
        let holes = (0..n)
            .filter(|&j| within[j][i] && depths[j] == depths[i] + 1)
            .map(|j| clockwise(shapes[j]))
            .collect();
        regions.push(CurveRegion2D {
            outer: shapes[i].ring(),
            holes,
        });
    }
    Ok(regions)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaCertificate2D {
    pub lower: f64,
    pub upper: f64,
}
impl AreaCertificate2D {
    pub fn midpoint(self) -> f64 {
        self.lower + (self.upper - self.lower) * 0.5
    }
}
fn shape_area(s: Shape) -> R<AreaCertificate2D> {
    let (lower, upper) = match s {
        Shape::Rect { lo, hi } => {
            let area = product(sum(hi[0], -lo[0], OP)?, sum(hi[1], -lo[1], OP)?, OP)?;
            (area, area)
        }
        Shape::Disk { radius, .. } => {
            let r2 = product(radius, radius, OP)?;
            (
                (PI.next_down() * r2).next_down(),
                (PI.next_up() * r2).next_up(),
            )
        }
    };
    if !lower.is_finite() || !upper.is_finite() || lower <= 0. {
        return Err(no(OP, "area enclosure is outside finite positive range"));
    }
    Ok(AreaCertificate2D { lower, upper })
}

/// Integrate material area using exact rectangle products and outward-rounded
/// pi intervals for disks. Revalidate all topology even for caller-built areas;
/// never return a scalar when the requested absolute uncertainty cannot hold.
pub fn region_area_2d(region: &CurveRegion2D) -> R<AreaCertificate2D> {
    if region.holes.len() >= LIMIT {
        return Err(invalid("holes", "too many holes"));
    }
    let outer = classify(&region.outer, OP)?;
    let mut holes = region
        .holes
        .iter()
        .map(|h| classify(h, OP).map(canonical))
        .collect::<R<Vec<_>>>()?;
    for (i, &h) in holes.iter().enumerate() {
        if !nested(h, outer, OP)? {
            return Err(deg(OP, "hole is not strictly inside outer ring"));
        }
        for &p in &holes[..i] {
            if !disjoint(p, h)? {
                return Err(deg(OP, "holes overlap, nest, touch or cannot be separated"));
            }
        }
    }
    holes.sort_by(|a, b| less_shape(*a, *b));
    let mut a = shape_area(outer)?;
    for h in holes {
        let b = shape_area(h)?;
        a = AreaCertificate2D {
            lower: (a.lower - b.upper).next_down(),
            upper: (a.upper - b.lower).next_up(),
        };
    }
    if !(a.lower > 0. && a.upper.is_finite() && a.upper - a.lower < 1e-6) {
        return Err(no(
            OP,
            "material area cannot be enclosed within absolute 1e-6",
        ));
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(lo: Point2, hi: Point2) -> Vec<Curve2D> {
        Shape::Rect { lo, hi }.ring()
    }
    fn disk(center: Point2, radius: f64) -> Vec<Curve2D> {
        Shape::Disk { center, radius }.ring()
    }
    #[test]
    fn nested_rooms_holes_islands_and_canonical_order() {
        let rings = vec![
            rect([0., 0.], [20., 20.]),
            rect([2., 2.], [18., 18.]),
            disk([10., 10.], 4.),
            disk([10., 10.], 1.),
            rect([30., 0.], [34., 4.]),
        ];
        let out = room_regions_2d(&rings).unwrap();
        assert_eq!(out.len(), 3);
        let mut reversed = rings.clone();
        reversed.reverse();
        for r in &mut reversed {
            *r = r.iter().rev().map(|c| c.reversed()).collect();
        }
        assert_eq!(room_regions_2d(&reversed).unwrap(), out);
        assert_eq!(out[0].holes.len(), 1);
        let a = region_area_2d(&out[0]).unwrap();
        assert!(a.lower <= 144. && a.upper >= 144.);
        let b = region_area_2d(&out[1]).unwrap();
        assert!(b.lower <= 15. * PI && b.upper >= 15. * PI);
        let c = region_area_2d(&out[2]).unwrap();
        assert_eq!(c.midpoint(), 16.);
        assert!(matches!(
            out[1].holes[0][0],
            Curve2D::Circle {
                sense: CurveSense2D::Reversed,
                ..
            }
        ));
    }
    #[test]
    fn uncertain_contact_crossing_and_duplicate_refused() {
        let a = rect([0., 0.], [10., 10.]);
        for b in [
            a.clone(),
            rect([0., 2.], [2., 4.]),
            rect([9., 2.], [12., 4.]),
            disk([5., 5.], 5.),
        ] {
            assert!(room_regions_2d(&[a.clone(), b]).is_err());
        }
        assert!(room_regions_2d(&[]).is_err());
    }
    #[test]
    fn multiple_holes_and_area_fail_closed() {
        let a = rect([0., 0.], [12., 10.]);
        let b = disk([2., 2.], 1.);
        let c = disk([9., 7.], 2.);
        let r = room_regions_2d(&[a.clone(), b.clone(), c.clone()]).unwrap();
        let q = region_area_2d(&r[0]).unwrap();
        assert!(q.lower <= 120. - 5. * PI && q.upper >= 120. - 5. * PI);
        assert!(region_area_2d(&CurveRegion2D {
            outer: a,
            holes: vec![b.clone(), b]
        })
        .is_err());
        assert!(region_area_2d(
            &Shape::Disk {
                center: [0., 0.],
                radius: 1e8
            }
            .section()
        )
        .is_err());
    }
}
