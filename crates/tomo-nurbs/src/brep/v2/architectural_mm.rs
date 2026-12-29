//! Explicit, bounded whole-millimetre authoring for straight cardinal geometry.
//! Integer grid arithmetic is authoritative at this command boundary. B-Rep
//! archives keep their unchanged binary64 metre representation: encode only
//! certified grid points, never snap a pre-existing off-grid coordinate.

use super::{
    primitives, sweep_extrude, validate, BodyId, BrepBodyV2, BrepV2Error, Curve3D, PCurve2D,
    RigidPlacement, Surface3D,
};
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use std::fmt;
use tomo_geom::{Plane, Vec3};

const MM_PER_METRE: f64 = 1000.;
const MAX_MM: i64 = 1 << 26;
const MAX_OUTLINE: usize = 64;
type Point2Mm = [i64; 2];
type R<T> = Result<T, BrepV2Error>;

fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "whole-millimetre authoring",
        reason: reason.into(),
    }
}
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "whole-millimetre authoring",
        reason: reason.into(),
    }
}

fn check_mm(mm: i64) -> R<i64> {
    if mm.unsigned_abs() > MAX_MM as u64 {
        Err(invalid("value exceeds the local 2^26 millimetre bound"))
    } else {
        Ok(mm)
    }
}

fn positive_mm(mm: i64) -> R<i64> {
    if check_mm(mm)? > 0 {
        Ok(mm)
    } else {
        Err(invalid("expected positive whole-millimetre dimensions"))
    }
}

fn encode(mm: i64) -> R<f64> {
    Ok(check_mm(mm)? as f64 / MM_PER_METRE)
}

pub(super) fn decode(metres: f64) -> R<i64> {
    let mm = (metres * MM_PER_METRE).round();
    // Round only to locate the unique candidate preimage. There is no
    // acceptance tolerance: re-encoding must equal the stored binary64
    // value exactly (the two representations of numeric zero are equal).
    if mm.abs() <= MAX_MM as f64 && mm / MM_PER_METRE == metres {
        Ok(mm as i64)
    } else {
        Err(unsupported(
            "coordinate is not a canonical whole millimetre within the local 2^26 millimetre bound",
        ))
    }
}

fn metres([x, y, z]: [i64; 3]) -> R<Vec3> {
    Ok(Vec3::new(encode(x)?, encode(y)?, encode(z)?))
}

fn xy_placement(origin_mm: [i64; 3]) -> R<RigidPlacement> {
    Ok(RigidPlacement::try_from(Plane {
        origin: metres(origin_mm)?,
        ..Plane::xy()
    })?)
}

fn cardinal(frame: Plane) -> bool {
    let axis = |v: Vec3| {
        let components = [v.x, v.y, v.z];
        components.iter().filter(|x| x.abs() == 1.).count() == 1
            && components.into_iter().all(|x| x == 0. || x.abs() == 1.)
    };
    axis(frame.x_axis)
        && axis(frame.y_axis)
        && axis(frame.normal)
        && frame.x_axis.cross(frame.y_axis) == frame.normal
}

fn recode_local(body: &mut BrepBodyV2, length: fn(f64) -> R<f64>) -> R<()> {
    let xyz = |p: Vec3| -> R<Vec3> { Ok(Vec3::new(length(p.x)?, length(p.y)?, length(p.z)?)) };
    let uv = |[u, v]: [f64; 2]| -> R<[f64; 2]> { Ok([length(u)?, length(v)?]) };
    let error = || unsupported("requires signed-cardinal planar faces with linear boundary charts");

    for vertex in &mut body.vertices {
        vertex.position = xyz(vertex.position)?;
    }
    for edge in &mut body.edges {
        let Curve3D::Line { start, end } = &mut edge.curve else {
            return Err(error());
        };
        *start = xyz(*start)?;
        *end = xyz(*end)?;
    }
    for coedge in &mut body.coedges {
        let PCurve2D::Line { start, end, .. } = &mut coedge.pcurve else {
            return Err(error());
        };
        *start = uv(*start)?;
        *end = uv(*end)?;
    }
    for face in &mut body.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            return Err(error());
        };
        if !cardinal(*frame) {
            return Err(error());
        }
        frame.origin = xyz(frame.origin)?;
        for r in [&mut face.domain.u, &mut face.domain.v] {
            r.min = length(r.min)?;
            r.max = length(r.max)?;
        }
    }
    Ok(())
}

pub(super) fn box_mm(id: BodyId, origin_mm: [i64; 3], size_mm: [i64; 3]) -> R<BrepBodyV2> {
    let [x, y, z] = size_mm;
    primitives::create_box(
        id,
        xy_placement(origin_mm)?,
        encode(positive_mm(x)?)?,
        encode(positive_mm(y)?)?,
        encode(positive_mm(z)?)?,
    )
}

/// Author a box from canonical absolute endpoints in a shared local datum.
pub(super) fn box_bounds_mm(
    id: BodyId,
    min_mm: [i64; 3],
    max_mm: [i64; 3],
    tolerance: f64,
) -> R<BrepBodyV2> {
    let (mut lo, mut hi) = ([0.; 3], [0.; 3]);
    for i in 0..3 {
        lo[i] = encode(min_mm[i])?;
        hi[i] = encode(max_mm[i])?;
        if min_mm[i] >= max_mm[i] {
            return Err(invalid("box bounds must increase on each axis"));
        }
    }
    let body = primitives::create_box_endpoints(id, lo, hi)?;
    validate::validate(&body, tolerance)?;
    if super::edit::certified_box_local_extents(&body, tolerance)? != [lo, hi] {
        return Err(unsupported("endpoint box proof disagrees"));
    }
    Ok(body)
}

pub(super) fn read_outline<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Point2Mm>, D::Error> {
    struct Outline;
    impl<'de> Visitor<'de> for Outline {
        type Value = Vec<Point2Mm>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {MAX_OUTLINE} pairs of integer millimetres")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            while result.len() < MAX_OUTLINE {
                match seq.next_element()? {
                    Some(p) => result.push(p),
                    None => return Ok(result),
                }
            }
            if seq.next_element::<de::IgnoredAny>()?.is_some() {
                return Err(de::Error::custom("whole-millimetre outline corner budget"));
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Outline)
}

fn orthogonal_outline(points: &[Point2Mm]) -> R<Vec<sweep_extrude::ProfileSegment>> {
    let n = points.len();
    if !(4..=MAX_OUTLINE).contains(&n) {
        return Err(invalid(
            "expected 4 to 64 outline corners without a closing duplicate",
        ));
    }
    for p in points.iter().flatten() {
        check_mm(*p)?;
    }
    let edges: Vec<_> = (0..n).map(|i| (points[i], points[(i + 1) % n])).collect();
    let along_u = |(a, b): (Point2Mm, Point2Mm)| a[1] == b[1];
    for (i, &(a, b)) in edges.iter().enumerate() {
        if (a[0] == b[0]) == (a[1] == b[1]) {
            return Err(invalid("outline needs nonzero axis-aligned segments"));
        }
        if along_u(edges[i]) == along_u(edges[(i + 1) % n]) {
            return Err(invalid(
                "consecutive outline segments must have a right-angle turn",
            ));
        }
        // For cardinal segments, overlapping closed AABBs are equivalent
        // to touching, crossing or collinear overlap. Adjacency is already
        // exact at the shared integer corner and perpendicular.
        for (j, &(c, d)) in edges.iter().enumerate().skip(i + 2) {
            if (i != 0 || j != n - 1)
                && (0..2)
                    .all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]))
            {
                return Err(invalid("outline crosses or touches a nonadjacent segment"));
            }
        }
    }
    Ok(edges
        .into_iter()
        .map(|(a, b)| sweep_extrude::ProfileSegment::Line {
            start: a.map(|v| v as f64),
            end: b.map(|v| v as f64),
        })
        .collect())
}

pub(super) fn extrude_orthogonal_prism_mm(
    id: BodyId,
    origin_mm: [i64; 3],
    outline_mm: &[Point2Mm],
    height_mm: i64,
    tolerance: f64,
) -> R<BrepBodyV2> {
    let placement = xy_placement(origin_mm)?;
    let profile = sweep_extrude::PlanarProfile {
        frame: Plane::xy(),
        outer: orthogonal_outline(outline_mm)?,
        holes: vec![],
    };
    let height = positive_mm(height_mm)? as f64;
    // The native extrusion builder receives exact integer coordinates on
    // an orthogonal XY profile and Z rail. Its chart endpoints/lengths
    // must remain on that grid before they can cross back into metres.
    let tolerance_mm = tolerance * MM_PER_METRE;
    let mut body =
        sweep_extrude::create_extrude_cardinal_xy_profile(id, &profile, height, tolerance_mm)?;
    validate::validate(&body, tolerance_mm)?;
    recode_local(&mut body, |mm| {
        if mm.fract() != 0. || mm.abs() > MAX_MM as f64 {
            return Err(unsupported(
                "generated chart is not a bounded integer millimetre",
            ));
        }
        encode(mm as i64)
    })?;
    body.placement = placement;
    validate::validate(&body, tolerance)?;
    Ok(body)
}

pub(super) fn moved_placement(
    body: &BrepBodyV2,
    displacement_mm: [i64; 3],
    tolerance: f64,
) -> R<RigidPlacement> {
    if body.coedges.len() > 4096 {
        return Err(unsupported("requires a bounded planar shell"));
    }
    let frame = body.placement.frame();
    if !cardinal(frame) {
        return Err(unsupported("requires a signed-cardinal body placement"));
    }
    let mut origin = [0; 3];
    for (i, coordinate) in [frame.origin.x, frame.origin.y, frame.origin.z]
        .into_iter()
        .enumerate()
    {
        // The operands are independently bounded; the sum fits i64 before
        // it is checked against the certified grid budget.
        origin[i] = check_mm(decode(coordinate)? + check_mm(displacement_mm[i])?)?;
    }
    validate::validate(body, tolerance)?;
    let mut grid = body.clone();
    grid.placement = RigidPlacement::try_from(Plane::xy())?;
    recode_local(&mut grid, |m| Ok(decode(m)? as f64))?;
    validate::validate(&grid, tolerance * MM_PER_METRE)?;
    Ok(RigidPlacement::try_from(Plane {
        origin: metres(origin)?,
        ..frame
    })?)
}

#[cfg(test)]
mod endpoint_tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        measure,
        projection::Dyadic,
        session::KernelSessionV2,
    };
    const T: f64 = 1e-9;

    fn bounds(b: &BrepBodyV2) -> [[f64; 3]; 2] {
        super::super::edit::certified_box_local_extents(b, T).unwrap()
    }
    fn exact_delta(a: f64, b: f64) -> Dyadic {
        Dyadic::from_f64(a)
            .unwrap()
            .sub(Dyadic::from_f64(b).unwrap())
            .unwrap()
    }
    fn contact(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> [i128; 3] {
        std::array::from_fn(|k| {
            exact_delta(a[1][k].min(b[1][k]), a[0][k].max(b[0][k]))
                .significand
                .signum()
        })
    }
    fn author(s: &mut KernelSessionV2, id: &str, lo: [i64; 3], hi: [i64; 3]) {
        let cmd: KernelCommandV2 = serde_json::from_value(
            serde_json::json!({"type":"box_bounds_mm","id":id,"min_mm":lo,"max_mm":hi}),
        )
        .unwrap();
        assert!(cmd.is_mutating());
        s.execute(cmd).unwrap();
    }
    fn body<'a>(s: &'a KernelSessionV2, id: &str) -> &'a BrepBodyV2 {
        s.entity(&EntityIdV2(id.into())).unwrap().body().unwrap()
    }

    #[test]
    fn endpoint_boxes_shared_planes_cold_archive_and_true_gaps() {
        let mut s = KernelSessionV2::new("endpoint-box-proof").unwrap();
        for (name, l, h, expected_v) in [
            ("a", [200, -240, 0], [300, 0, 1500], 0.036),
            ("b", [300, -240, 0], [500, 0, 1500], 0.072),
            ("gap", [301, -240, 0], [501, 0, 1500], 0.072),
            ("overlap", [299, -240, 0], [499, 0, 1500], 0.072),
            ("edge-only", [300, 0, 0], [500, 240, 1500], 0.072),
            ("cap", [200, -240, 1500], [500, 0, 1740], 0.01728),
        ] {
            author(&mut s, name, l, h);
            let b = body(&s, name);
            assert_eq!(b.placement.frame(), Plane::xy());
            assert_eq!(
                (
                    b.vertices.len(),
                    b.edges.len(),
                    b.faces.len(),
                    b.coedges.len()
                ),
                (8, 12, 6, 24)
            );
            assert_eq!(
                bounds(b),
                [l.map(|n| n as f64 / 1000.), h.map(|n| n as f64 / 1000.)]
            );
            let measured = measure::volume_centroid(b, T).unwrap();
            assert!(
                (measured.volume - expected_v).abs() < 1e-12,
                "{name}: {}",
                measured.volume
            );
        }
        let a = bounds(body(&s, "a"));
        let b = bounds(body(&s, "b"));
        assert_eq!(contact(a, b), [0, 1, 1]);
        assert_eq!(contact(a, bounds(body(&s, "gap"))), [-1, 1, 1]);
        assert_eq!(contact(a, bounds(body(&s, "overlap"))), [1, 1, 1]);
        assert_eq!(contact(a, bounds(body(&s, "edge-only"))), [0, 0, 1]);
        assert_eq!(contact(a, bounds(body(&s, "cap"))), [1, 1, 0]);
        assert_eq!(contact(b, bounds(body(&s, "cap"))), [1, 1, 0]);
        assert_eq!(a[1][0].to_bits(), b[0][0].to_bits());
        let raw = s.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("cold", &raw).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
        assert_eq!(
            contact(bounds(body(&cold, "a")), bounds(body(&cold, "b"))),
            [0, 1, 1]
        );
        // The two prior BoxMm origin+size failures are exact dyadic signs,
        // not a rounded floating-point world bound or an epsilon test.
        for (origin, size, endpoint, sign) in [(200, 100, 300, 1), (900, 200, 1100, -1)] {
            let old = box_mm(BodyId("legacy".into()), [origin, 0, 0], [size, 240, 1500]).unwrap();
            let local = bounds(&old)[1][0];
            let world = Dyadic::from_f64(old.placement.frame().origin.x)
                .unwrap()
                .add(Dyadic::from_f64(local).unwrap())
                .unwrap();
            assert_eq!(
                world
                    .sub(Dyadic::from_f64(encode(endpoint).unwrap()).unwrap())
                    .unwrap()
                    .significand
                    .signum(),
                sign
            );
        }
    }
    #[test]
    fn endpoint_box_invalid_bounds_atomic() {
        let mut s = KernelSessionV2::new("endpoint-box-negative").unwrap();
        author(&mut s, "valid", [-200, 0, 0], [0, 240, 1500]);
        let before = s.export_checkpoint_json().unwrap();
        for (lo, hi) in [
            ([0, 0, 0], [0, 240, 1500]),
            ([0, 0, 0], [-1, 240, 1500]),
            ([0, 0, 0], [1 << 27, 240, 1500]),
            ([i64::MIN, 0, 0], [0, 240, 1500]),
        ] {
            assert!(s
                .execute(KernelCommandV2::BoxBoundsMm {
                    id: BodyId("invalid".into()),
                    min_mm: lo,
                    max_mm: hi
                })
                .is_err());
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
        }
    }
}
