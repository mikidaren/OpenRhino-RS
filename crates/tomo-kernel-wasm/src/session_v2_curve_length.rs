//! Length of authored standalone V2 curves without display tessellation.
//! Keep legacy analytic formulas; other native NURBS use kernel arc length,
//! numerically integrated within the existing Divide tolerance when needed.
use std::f64::consts::TAU;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{session::KernelSessionErrorV2, BrepV2Error, Curve3D, RigidPlacement};

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "curve_length",
        reason: reason.into(),
    }
}

fn checked_positive(metres: f64) -> Result<f64, BrepV2Error> {
    if metres.is_finite() && metres > 0. {
        Ok(metres)
    } else {
        Err(unsupported("length is zero or not representable in metres"))
    }
}

fn span(a: Vec3, b: Vec3) -> Result<f64, BrepV2Error> {
    let d = b - a;
    checked_positive(d.x.hypot(d.y).hypot(d.z))
}

/// Report the length in metres from authored geometry, using numerical
/// arc length on the native support when no analytic formula is used.
pub fn exact_curve_length_v2(curve: &Curve3D) -> Result<f64, BrepV2Error> {
    match curve {
        Curve3D::Line { start, end } => span(*start, *end),
        Curve3D::Circle { frame, radius } => {
            RigidPlacement::try_from(*frame)?;
            checked_positive(TAU * checked_positive(*radius)?)
        }
        Curve3D::Arc { frame, radius, angles } => {
            RigidPlacement::try_from(*frame)?;
            let angle = angles.max - angles.min;
            if !angle.is_finite() || !(0. ..TAU).contains(&angle) || angle == 0. {
                return Err(unsupported("expected a finite, nonempty arc shorter than one turn"));
            }
            checked_positive(checked_positive(*radius)? * angle)
        }
        authored @ Curve3D::NurbsCurve { curve } => {
            let n = curve.control_points.len();
            // Match the exact authored Polyline/Rectangle codec, not the
            // closed flag or a visual approximation of curve shape.
            if curve.degree != 1 || !(2..=65_536).contains(&n) ||
                curve.knots.len() != n + 2 || curve.knots[0] != 0. ||
                curve.knots[n + 1] != (n - 1) as f64 ||
                !curve.knots[1..=n].iter().enumerate().all(|(i, &k)| k == i as f64) ||
                !curve.control_points.iter().all(|p| p.weight == 1.)
            {
                return authored.station_arc_length().map_err(|error| match error {
                    KernelSessionErrorV2::Geometry(geometry) => geometry,
                    other => unsupported(&other.to_string()),
                });
            }
            let first = curve.control_points[0].pos;
            let last = curve.control_points[n - 1].pos;
            if curve.closed != (first == last) || curve.closed && n < 4 {
                return Err(unsupported("invalid authored closing endpoint"));
            }
            // Kahan summation retains small spans following long ones. The
            // closing segment is already present once in the control ring.
            let (mut sum, mut correction) = (0., 0.);
            for pair in curve.control_points.windows(2) {
                let term = span(pair[0].pos, pair[1].pos)? - correction;
                let next = sum + term;
                checked_positive(next)?;
                correction = (next - sum) - term;
                sum = next;
            }
            checked_positive(sum)
        }
        Curve3D::Ellipse { .. } => Err(unsupported("ellipse length is outside the certified standalone classes")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::KernelSessionV2, ParameterRange,
    };
    fn p(x:f64, y:f64) -> Vec3 { Vec3::new(x, y, 0.) }
    fn frame() -> RigidPlacement {
        RigidPlacement::try_from(Plane {origin:p(10.,20.),..Plane::xy()}).unwrap()
    }
    fn authored(command: KernelCommandV2) -> Curve3D {
        let mut s = KernelSessionV2::new("length-tests").unwrap();
        s.execute(command).unwrap();
        let Some(KernelEntityV2::Curve {curve,..}) = s.entity(&EntityIdV2("curve".into()))
        else {panic!("authored standalone curve")};
        curve.clone()
    }
    #[test]
    fn authored_line_polyline_and_rectangle_are_measured_by_segments() {
        let id=||EntityIdV2("curve".into());
        let points=vec![p(0.,0.),p(3.,0.),p(3.,4.)];
        for (command, expected) in [
            (KernelCommandV2::Line {id:id(),start:p(0.,0.),end:p(3.,4.)},5.),
            (KernelCommandV2::Polyline {id:id(),points:points.clone(),closed:false},7.),
            (KernelCommandV2::Polyline {id:id(),points,closed:true},12.),
            (KernelCommandV2::Rectangle {id:id(),placement:frame(),width:3.,height:4.},14.),
        ] {
            assert_eq!(exact_curve_length_v2(&authored(command)).unwrap(),expected);
        }
    }
    #[test]
    fn rigid_placement_does_not_change_analytic_length() {
        let id=||EntityIdV2("curve".into());
        let circle=authored(KernelCommandV2::Circle {id:id(),placement:frame(),radius:2.});
        let arc=authored(KernelCommandV2::Arc {id:id(),placement:frame(),radius:2.,angles:ParameterRange {min:0.,max:FRAC_PI_2}});
        assert_eq!(exact_curve_length_v2(&circle).unwrap(),4.*PI);
        assert_eq!(exact_curve_length_v2(&arc).unwrap(),PI);
    }
    #[test]
    fn other_native_nurbs_use_authored_rational_geometry() {
        let id=||EntityIdV2("curve".into());
        let weighted=authored(KernelCommandV2::NurbsCurve {id:id(),degree:1,knots:vec![2.,2.,3.,7.,7.],
            controls:vec![[0.,0.,0.,2.],[3.,0.,0.,3.],[3.,4.,0.,5.]],closed:false});
        assert_eq!(exact_curve_length_v2(&weighted).unwrap(),7.);
        let rational_arc=authored(KernelCommandV2::NurbsCurve {id:id(),degree:2,knots:vec![2.,2.,2.,7.,7.,7.],
            controls:vec![[2.,0.,0.,1.],[2.,2.,0.,std::f64::consts::FRAC_1_SQRT_2],[0.,2.,0.,1.]],closed:false});
        assert!((exact_curve_length_v2(&rational_arc).unwrap()-PI).abs() <= 1e-9);
    }
    #[test]
    fn unsupported_geometry_and_overflow_still_refuse_instead_of_estimating() {
        assert!(exact_curve_length_v2(&Curve3D::Line {start:p(-f64::MAX,0.),end:p(f64::MAX,0.)}).is_err());
        assert!(exact_curve_length_v2(&Curve3D::Ellipse {frame:Plane::xy(),radius_x:2.,radius_y:1.}).is_err());
    }
}

