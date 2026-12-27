//! Exact-session read-only four-point angle. Driven solely by SI world points.
use serde::{
    de::{self, value::MapAccessDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use std::fmt;
use tomo_geom::Vec3;

#[derive(Clone, Copy)]
pub(super) struct AnglePointV2(pub(super) Vec3);

impl<'de> Deserialize<'de> for AnglePointV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Record {
            x: f64,
            y: f64,
            z: f64,
        }

        struct PointVisitor;
        impl<'de> Visitor<'de> for PointVisitor {
            type Value = AnglePointV2;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a named angle point with finite x, y and z")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let Record { x, y, z } = Record::deserialize(MapAccessDeserializer::new(map))?;
                if [x, y, z].iter().any(|n| !n.is_finite()) {
                    return Err(de::Error::custom("non-finite angle point"));
                }
                Ok(AnglePointV2(Vec3::new(x, y, z)))
            }
        }

        deserializer.deserialize_map(PointVisitor)
    }
}

pub(super) struct AngleMeasurementV2 {
    pub(super) radians: f64,
    pub(super) degrees: f64,
}

fn unit_direction(from: AnglePointV2, to: AnglePointV2) -> Option<Vec3> {
    let delta = to.0 - from.0;
    if [delta.x, delta.y, delta.z].iter().any(|n| !n.is_finite()) {
        return None;
    }
    let scale = delta.x.abs().max(delta.y.abs()).max(delta.z.abs());
    if scale == 0. {
        return None;
    }

    // Unlike multiplying by 1/scale, division also works for subnormal legs.
    // Length now uses squared components <= 1 without overflow; at least one
    // component has magnitude 1, so its denominator cannot underflow.
    let scaled = Vec3::new(delta.x / scale, delta.y / scale, delta.z / scale);
    let length = scaled.length();
    Some(Vec3::new(scaled.x / length, scaled.y / length, scaled.z / length))
}

pub(super) fn measure_angle_v2(
    from1: AnglePointV2, to1: AnglePointV2, from2: AnglePointV2, to2: AnglePointV2,
) -> Option<AngleMeasurementV2> {
    let u = unit_direction(from1, to1)?;
    let v = unit_direction(from2, to2)?;
    let cross = u.cross(v);
    // Retain tiny cross products rather than squaring them into zero.
    let sine = cross.x.hypot(cross.y).hypot(cross.z);
    let cosine = u.dot(v).clamp(-1., 1.);
    let radians = sine.atan2(cosine);
    let degrees = radians.to_degrees();
    (radians.is_finite() && degrees.is_finite())
        .then_some(AngleMeasurementV2 { radians, degrees })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn point(x: f64, y: f64, z: f64) -> AnglePointV2 {
        AnglePointV2(Vec3::new(x, y, z))
    }

    fn angle(a: [f64; 3], b: [f64; 3]) -> Option<AngleMeasurementV2> {
        let zero = point(0., 0., 0.);
        measure_angle_v2(zero, point(a[0],a[1],a[2]), zero, point(b[0],b[1],b[2]))
    }

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-12, "{a} != {b}");
    }

    #[test]
    fn four_named_points_measure_independently_translated_rays() {
        let measurement = measure_angle_v2(
            point(5., 9., 1.), point(7., 9., 1.),
            point(20., 7., 5.), point(19., 8., 5.),
        ).unwrap();
        approx(measurement.radians, 3. * PI / 4.);
        approx(measurement.degrees, 135.);
        let right = angle([0.,0.,1.],[1.,0.,0.]).unwrap();
        approx(right.radians, FRAC_PI_2);
        approx(right.degrees, 90.);
    }

    #[test]
    fn same_and_opposite_rays_are_distinguished() {
        let same = angle([2.,4.,6.],[1.,2.,3.]).unwrap();
        assert_eq!(same.radians, 0.);
        assert_eq!(same.degrees, 0.);
        let opposite = angle([2.,4.,6.],[-1.,-2.,-3.]).unwrap();
        assert_eq!(opposite.radians, PI);
        assert_eq!(opposite.degrees, 180.);
    }

    #[test]
    fn finite_extremes_and_nearly_parallel_nonzero_angles_remain_measurable() {
        let tiny = f64::from_bits(1);
        let big = f64::MAX;
        approx(angle([big,big,0.],[-big,big,0.]).unwrap().radians, FRAC_PI_2);
        approx(angle([tiny,0.,0.],[0.,tiny,0.]).unwrap().radians, FRAC_PI_2);
        assert_eq!(angle([1.,0.,0.],[1.,tiny,0.]).unwrap().radians, tiny);
    }

    #[test]
    fn collapsed_nonfinite_and_unrepresentable_differences_are_refused() {
        let zero = point(0.,0.,0.);
        assert!(angle([0.,-0.,0.],[1.,0.,0.]).is_none());
        assert!(angle([1.,0.,0.],[0.,0.,0.]).is_none());
        assert!(angle([f64::NAN,0.,0.],[1.,0.,0.]).is_none());
        assert!(angle([f64::INFINITY,0.,0.],[1.,0.,0.]).is_none());
        assert!(measure_angle_v2(
            point(-f64::MAX,0.,0.), point(f64::MAX,0.,0.), zero, point(1.,0.,0.)
        ).is_none());
    }

    #[test]
    fn wire_accepts_only_strict_named_finite_points() {
        let valid: AnglePointV2 = serde_json::from_str(r#"{"z":3,"x":1,"y":2}"#).unwrap();
        assert_eq!(valid.0,Vec3::new(1.,2.,3.));
        for invalid in [
            "[1,2,3]",
            r#"{"x":1,"x":2,"y":2,"z":3}"#,
            r#"{"x":1,"y":2,"z":3,"w":4}"#,
            r#"{"x":1,"y":2}"#,
            r#"{"x":1e400,"y":2,"z":3}"#,
            r#"{"x":null,"y":2,"z":3}"#,
        ] {
            assert!(serde_json::from_str::<AnglePointV2>(invalid).is_err(),"{invalid}");
        }
    }
}
