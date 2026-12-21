use super::*;

// The STEP real fields are decoded to binary64. Subtract source
// coordinates before scaling lengths, so independent metre rounding cannot
// hide a difference that is present in the decoded source coordinates.
pub(super) fn planar_source_vertex_on_line(
    vertex: Vec3,
    anchor: Vec3,
    ratios: Vec3,
    dir: Vec3,
    scale: f64,
) -> bool {
    let shift = vertex - anchor;
    let exact_difference = |(a, b, c): (f64, f64, f64)| {
        let e = c - a;
        c.is_finite() && (a - (c - e)) + (-b - e) == 0.
    };
    let exact_product = |a: f64, b: f64| {
        if a == 0. || b == 0. {
            return Some((0., 0.));
        }
        let p = a * b;
        // In this exponent range even the low term of TwoProduct is
        // representable, so equality cannot be a subnormal underflow alias.
        (p.is_finite() && p.abs() >= f64::MIN_POSITIVE * 9_007_199_254_740_992.)
            .then(|| (p, a.mul_add(b, -p)))
    };
    if [
        (vertex.x, anchor.x, shift.x),
        (vertex.y, anchor.y, shift.y),
        (vertex.z, anchor.z, shift.z),
    ]
    .into_iter()
    .all(exact_difference)
        && [
            (shift.x, ratios.y, shift.y, ratios.x),
            (shift.y, ratios.z, shift.z, ratios.y),
            (shift.z, ratios.x, shift.x, ratios.z),
        ]
        .into_iter()
        .all(|(a, b, c, d)| {
            exact_product(a, b)
                .zip(exact_product(c, d))
                .is_some_and(|(p, q)| p == q)
        })
    {
        // Far but exactly collinear non-cardinal anchors do not lose their
        // proof to cancellation in an approximate normalized cross product.
        return true;
    }
    let relative = shift * scale;
    let axial = [dir.x, dir.y, dir.z]
        .into_iter()
        .filter(|&x| x != 0.)
        .count()
        == 1;
    let residual = relative.cross(dir).length();
    let magnitude = if axial { residual } else { relative.length() };
    let uncertainty = 64. * f64::EPSILON * magnitude;
    (residual + uncertainty).next_up() <= 1e-9
}

pub(super) fn projected(f: Plane, p: Vec3) -> R<[f64; 2]> {
    let d = p - f.origin;
    check(
        d.dot(f.normal).abs() <= 128. * f64::EPSILON * d.length().max(1.),
        "trim endpoint off supporting plane",
    )?;
    Ok([d.dot(f.x_axis), d.dot(f.y_axis)])
}
pub(super) const TURN: f64 = std::f64::consts::TAU;
pub(super) fn phase(frame: Plane, v: Vec3) -> f64 {
    let x = v.dot(frame.x_axis);
    let y = v.dot(frame.y_axis);
    // Do not create an extra revolution from tiny off-axis representational noise.
    if y.abs() <= 32. * f64::EPSILON * x.abs() {
        if x < 0. {
            std::f64::consts::PI
        } else {
            0.
        }
    } else {
        y.atan2(x).rem_euclid(TURN)
    }
}
pub(super) fn linear(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}
// In canonical periodic trims, the surface lies to the left of traversal.
// A generatrix travelled upwards therefore occupies u=2π, not u=0.
// The rule concerns geometry and sense, not the order or names of entities.
pub(super) fn trim(s: &Surface3D, e: &Edge, o: Orientation, face: Orientation) -> R<PCurve2D> {
    if let Surface3D::NurbsSurface { surface } = s {
        return natural_trim(surface, e, o);
    }
    let fw = o == Orientation::Forward;
    let directed = |a, b| if fw { linear(a, b) } else { linear(b, a) };
    match (s, &e.curve) {
        (Surface3D::Plane { frame }, Curve3D::Line { start, end }) => Ok(directed(
            projected(*frame, *start)?,
            projected(*frame, *end)?,
        )),
        (Surface3D::Plane { frame }, Curve3D::NurbsCurve { curve }) => {
            // Affine projection commutes with homogeneous B-spline evaluation.
            // Check every control, not merely the endpoints or samples.
            curve.validate()?;
            let (u0, u1) = curve.domain();
            check(
                !curve.closed
                    && !curve.control_points.is_empty()
                    && curve.knots.iter().take(curve.degree + 1).all(|v| *v == u0)
                    && curve
                        .knots
                        .iter()
                        .rev()
                        .take(curve.degree + 1)
                        .all(|v| *v == u1),
                "planar spline trim must be full and clamped",
            )?;
            let reversed;
            let c = if fw {
                curve
            } else {
                reversed = curve.reverse();
                reversed.validate()?;
                &reversed
            };
            let control_points = c
                .control_points
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: projected(*frame, p.pos)?,
                        weight: p.weight,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            Ok(PCurve2D::NurbsCurve {
                degree: c.degree,
                knots: c.knots.clone(),
                control_points,
                domain: e.domain,
            })
        }
        (Surface3D::Plane { frame }, Curve3D::Circle { frame: c, radius }) => {
            let center = projected(*frame, c.origin)?;
            check(
                frame.x_axis == c.x_axis && frame.y_axis == c.y_axis,
                "noncanonical circle on plane requires explicit 2D trim",
            )?;
            Ok(PCurve2D::Arc {
                center,
                radius: *radius,
                angles: e.domain,
                reversed: !fw,
            })
        }
        (
            Surface3D::Cylinder { frame, .. }
            | Surface3D::Cone {
                apex_frame: frame, ..
            },
            Curve3D::Line { start, end },
        ) => {
            let a = (*start - frame.origin).dot(frame.normal);
            let b = (*end - frame.origin).dot(frame.normal);
            let uphill = (b > a) == fw;
            let radial =
                |v: Vec3| v - frame.origin - frame.normal * ((v - frame.origin).dot(frame.normal));
            let (r1, r2) = (radial(*start), radial(*end));
            let phase = phase(*frame, if r1.length() > r2.length() { r1 } else { r2 });
            let u = phase
                + if uphill == (face == Orientation::Forward) {
                    TURN
                } else {
                    0.
                };
            Ok(directed([u, a], [u, b]))
        }
        (
            Surface3D::Cylinder { frame, .. }
            | Surface3D::Cone {
                apex_frame: frame, ..
            },
            Curve3D::Circle { frame: c, .. },
        ) => {
            let h = (c.origin - frame.origin).dot(frame.normal);
            if c.x_axis == frame.x_axis && c.y_axis == frame.y_axis {
                Ok(directed([e.domain.min, h], [e.domain.max, h]))
            } else if matches!(s, Surface3D::Cone { .. })
                && c.x_axis == frame.x_axis
                && c.y_axis == -frame.y_axis
                && c.normal == -frame.normal
                && e.domain.min == 0.
                && e.domain.max == TURN
            {
                Ok(directed([TURN, h], [0., h]))
            } else {
                Err(err("noncanonical axial ring"))
            }
        }
        (
            Surface3D::Sphere { frame, radius },
            Curve3D::Circle {
                frame: c,
                radius: r,
            },
        ) => {
            check(
                c == frame && radius == r,
                "sphere limited to equator trimming",
            )?;
            Ok(directed([0., 0.], [TURN, 0.]))
        }
        (
            Surface3D::Torus {
                frame,
                major_radius,
                minor_radius,
            },
            Curve3D::Circle {
                frame: c,
                radius: r,
            },
        ) => {
            if c == frame && *r == major_radius + minor_radius {
                let v = if fw == (face == Orientation::Forward) {
                    0.
                } else {
                    TURN
                };
                return Ok(directed([0., v], [TURN, v]));
            }
            check(
                c.origin == frame.origin + frame.x_axis * (*major_radius)
                    && c.x_axis == frame.x_axis
                    && c.y_axis == frame.normal
                    && *r == *minor_radius,
                "not a natural torus seam",
            )?;
            let u = if fw == (face == Orientation::Forward) {
                TURN
            } else {
                0.
            };
            Ok(directed([u, 0.], [u, TURN]))
        }
        _ => Err(err("unsupported edge/surface trimming combination")),
    }
}
pub(super) fn d_plane_support(d: &Data, id: u64, scale: f64) -> R<Surface3D> {
    let a = d.args(id, "PLANE", 2)?;
    let ax = a[1].id()?;
    let mut frame = d.frame(ax, scale)?;
    let axis = d.args(ax, "AXIS2_PLACEMENT_3D", 4)?;
    let x_raw = d.triple(axis[3].id()?, "DIRECTION")?;
    let z_raw = d.triple(axis[2].id()?, "DIRECTION")?;
    let x = x_raw.normalize();
    // STEP projects the reference direction onto the normal plane. An
    // exactly orthogonal signed cardinal unit direction is already that
    // projection; two cross products can change it by one ULP on a skew wall.
    let signed_axis = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
        .into_iter()
        .any(|u| x == u || x == u * -1.);
    let authored_cardinal = [x_raw.x, x_raw.y, x_raw.z]
        .iter()
        .filter(|&&v| v != 0.)
        .count()
        == 1;
    if signed_axis && authored_cardinal && x.dot(z_raw) == 0. {
        frame.x_axis = x;
    }
    Ok(Surface3D::Plane {
        frame: RigidPlacement::try_from(frame)?.frame(),
    })
}
pub(super) fn support(d: &Data, id: u64, scale: f64) -> R<Surface3D> {
    let v = d.get(id)?;
    if v.is("B_SPLINE_SURFACE_WITH_KNOTS") || matches!(v, Val::List(_)) {
        return Ok(Surface3D::NurbsSurface {
            surface: natural_surface(d, id, scale)?,
        });
    }
    let Val::Call(k, a) = v else {
        return Err(err("unsupported complex surface"));
    };
    let arity = match k.as_str() {
        "PLANE" => 2,
        "SPHERICAL_SURFACE" | "CYLINDRICAL_SURFACE" => 3,
        "CONICAL_SURFACE" | "TOROIDAL_SURFACE" => 4,
        _ => return Err(err("unsupported supporting surface")),
    };
    check(a.len() == arity, "invalid surface fields")?;
    let frame = d.frame(a[1].id()?, scale)?;
    Ok(match k.as_str() {
        "PLANE" => Surface3D::Plane { frame },
        "SPHERICAL_SURFACE" => Surface3D::Sphere {
            frame,
            radius: a[2].real()? * scale,
        },
        "CYLINDRICAL_SURFACE" => Surface3D::Cylinder {
            frame,
            radius: a[2].real()? * scale,
        },
        "CONICAL_SURFACE" => {
            check(a[2].real()? == 0., "cone placement not at apex")?;
            Surface3D::Cone {
                apex_frame: frame,
                semi_angle: a[3].real()?,
            }
        }
        _ => Surface3D::Torus {
            frame,
            major_radius: a[2].real()? * scale,
            minor_radius: a[3].real()? * scale,
        },
    })
}
