//! Explicit nonperiodic U bounds on a single open analytic cylinder.
//! Unlike a closed seam, neither axial generator may choose another orbit.
use super::*;
pub(super) fn write(w: &mut Writer, ctx: u64, support: u64, c: &Coedge) -> R<u64> {
    let PCurve2D::Line { start, end, domain } = c.pcurve else {
        return Err(err("nonlinear open-cylinder chart"));
    };
    check(domain == UNIT, "unexpected open-cylinder pcurve domain")?;
    let (a, b) = if c.orientation == Orientation::Forward {
        (start, end)
    } else {
        (end, start)
    };
    let d = if b[0] > a[0] && a[1] == b[1] {
        "1.,0."
    } else if b[1] > a[1] && a[0] == b[0] {
        "0.,1."
    } else {
        return Err(err("expected increasing finite cylinder master"));
    };
    let pt = w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(a[0]),
        real(a[1])
    ));
    let dir = w.put(format!("DIRECTION('',({d}))"));
    let v = w.put(format!("VECTOR('',#{dir},1.)"));
    let cv = w.put(format!("LINE('',#{pt},#{v})"));
    let rp = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{cv}),#{ctx})"));
    Ok(w.put(format!("PCURVE('',#{support},#{rp})")))
}
pub(super) fn read(t: &StepTrim2d, s: &Surface3D, e: &Edge, dir: Orientation) -> R<PCurve2D> {
    let (StepTrim2d::CylinderLine { anchor, axis }, Surface3D::Cylinder { frame, radius }) = (t, s)
    else {
        return Err(err("expected open-cylinder surface association"));
    };
    let [u, v] = *anchor;
    let angle = [
        0.,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
        std::f64::consts::PI + std::f64::consts::FRAC_PI_2,
        TURN,
    ];
    let j = angle
        .iter()
        .position(|&x| u == x)
        .ok_or_else(|| err("noncardinal open cylinder anchor"))?;
    let out = match (&e.curve, axis) {
        (
            Curve3D::Arc {
                frame: f,
                radius: r,
                angles,
            },
            0,
        ) => {
            check(
                u == angles.min
                    && *angles == e.domain
                    && r == radius
                    && *f
                        == Plane {
                            origin: frame.origin + frame.normal * v,
                            ..*frame
                        },
                "cylinder arc master disagrees with owner radius, height, frame or interval",
            )?;
            [angles.max, v]
        }
        (Curve3D::Line { start, end }, 1) => {
            let radial = match j % 4 {
                0 => frame.x_axis,
                1 => frame.y_axis,
                2 => -frame.x_axis,
                _ => -frame.y_axis,
            };
            let h = (*end - frame.origin).dot(frame.normal);
            let lift = |z| (frame.origin + frame.normal * z) + radial * *radius;
            check(
                *start == lift(v) && *end == lift(h) && h > v && e.domain == UNIT,
                "finite cylinder generator does not lift from its authored chart",
            )?;
            [u, h]
        }
        _ => {
            return Err(err(
                "unexpected finite cylinder owner axis/model master pair",
            ))
        }
    };
    Ok(if dir == Orientation::Forward {
        linear(*anchor, out)
    } else {
        linear(out, *anchor)
    })
}
