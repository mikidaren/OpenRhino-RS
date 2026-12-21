use super::*;

// The coordinates of a native planar chart are both lengths; a cylinder
// chart's first coordinate is an angle and its second coordinate a length.
// Do not infer the units from face names, or from the 2D coordinate count.
pub(super) enum StepTrim2d {
    Spline(crate::NurbsCurve),
    RuledIso {
        start: [f64; 2],
        end: [f64; 2],
        domain: ParameterRange,
    },
    CylinderLine {
        anchor: [f64; 2],
        axis: usize,
    },
    ConeLine {
        anchor: [f64; 2],
        axis: usize,
    },
    PlanarCircle {
        center: [f64; 2],
        radius: f64,
    },
    SweepLine {
        start: [f64; 2],
        end: [f64; 2],
    },
    FiniteArc {
        center: [f64; 2],
        radius: f64,
        angles: ParameterRange,
        reverse_basis: bool,
    },
}
pub(super) fn pair(d: &Data, id: u64, kind: &str) -> R<[f64; 2]> {
    let a = d.args(id, kind, 2)?[1].list()?;
    let [u, v] = a else {
        return Err(err("expected exactly two chart coordinates"));
    };
    Ok([u.real()?, v.real()?])
}
pub(super) fn finite_arc(range: ParameterRange) -> R<()> {
    check(
        range.min.is_finite()
            && range.max.is_finite()
            && range.min >= 0.
            && range.max <= TURN
            && range.max > range.min
            && range.max - range.min < TURN,
        "finite arc needs a finite increasing interval within one nonwrapped turn",
    )
}
// The outer advanced edge is SURFACE_CURVE, not TRIMMED_CURVE. Both its
// model curve and the explicit pcurve are bounded arcs with the same locus.
pub(super) fn directed_arc(d: &Data, id: u64) -> R<(u64, ParameterRange, bool)> {
    let t = d.args(id, "TRIMMED_CURVE", 6)?;
    let reverse = t[4].sense()? == Orientation::Reversed;
    check(
        t[5].atom()? == ".PARAMETER.",
        "finite circle trim requires PARAMETER master",
    )?;
    let param = |v: &Val| -> R<f64> {
        let a = v.list()?;
        let [p] = a else {
            return Err(err("expected exactly one finite-arc trim value"));
        };
        p.args("PARAMETER_VALUE", 1)?[0].real()
    };
    let (first, last) = (param(&t[2])?, param(&t[3])?);
    let (min, max) = if reverse {
        (last, first)
    } else {
        (first, last)
    };
    let angles = ParameterRange { min, max };
    finite_arc(angles)?;
    Ok((t[1].id()?, angles, reverse))
}
pub(super) fn trimmed_arc(d: &Data, id: u64) -> R<(u64, ParameterRange)> {
    let (basis, angles, reverse) = directed_arc(d, id)?;
    check(!reverse, "reversed finite model curve is unsupported")?;
    Ok((basis, angles))
}
pub(super) fn put_trimmed_arc(w: &mut Writer, circle: u64, angles: ParameterRange) -> R<u64> {
    finite_arc(angles)?;
    Ok(w.put(format!(
        "TRIMMED_CURVE('',#{circle},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),.T.,.PARAMETER.)",
        real(angles.min),
        real(angles.max)
    )))
}
pub(super) fn chart_circle(d: &Data, id: u64, scale: f64) -> R<([f64; 2], f64)> {
    let a = d.args(id, "CIRCLE", 3)?;
    let f = d.args(a[1].id()?, "AXIS2_PLACEMENT_2D", 3)?;
    let p = pair(d, f[1].id()?, "CARTESIAN_POINT")?;
    let q = pair(d, f[2].id()?, "DIRECTION")?;
    check(
        q[0] > 0. && q[1] == 0.,
        "noncanonical planar pcurve circle parameter direction",
    )?;
    Ok(([p[0] * scale, p[1] * scale], a[2].real()? * scale))
}
pub(super) fn use_finite_arc(
    center: [f64; 2],
    radius: f64,
    angles: ParameterRange,
    e: &Edge,
    s: &Surface3D,
    o: Orientation,
) -> R<PCurve2D> {
    let (
        Surface3D::Plane { frame },
        Curve3D::Arc {
            frame: c,
            radius: r,
            angles: a,
        },
    ) = (s, &e.curve)
    else {
        return Err(err("finite arc pcurve requires a planar circular edge"));
    };
    check(
        frame.x_axis == c.x_axis
            && frame.y_axis == c.y_axis
            && angles == *a
            && angles == e.domain
            && radius == *r
            && center == projected(*frame, c.origin)?,
        "finite arc chart does not agree with the directed model edge",
    )?;
    Ok(PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed: o == Orientation::Reversed,
    })
}

pub(super) fn trimmed_line_refs(d: &Data, id: u64) -> R<([u64; 2], u64)> {
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    check(
        a[4].sense()? == Orientation::Forward && a[5].atom()? == ".CARTESIAN.",
        "swept generator requires forward CARTESIAN line trims",
    )?;
    let refs = |v: &Val| -> R<u64> {
        let p = v.refs()?;
        let [n] = p.as_slice() else {
            return Err(err("line trim requires one Cartesian point per end"));
        };
        Ok(*n)
    };
    let basis = a[1].id()?;
    let l = d.args(basis, "LINE", 3)?;
    check(
        d.args(l[2].id()?, "VECTOR", 3)?[2].real()? > 0.,
        "nonpositive line speed",
    )?;
    Ok(([refs(&a[2])?, refs(&a[3])?], basis))
}
pub(super) fn chart_line(d: &Data, id: u64) -> R<([f64; 2], [f64; 2])> {
    let ([p, q], basis) = trimmed_line_refs(d, id)?;
    let (start, end) = (
        pair(d, p, "CARTESIAN_POINT")?,
        pair(d, q, "CARTESIAN_POINT")?,
    );
    let l = d.args(basis, "LINE", 3)?;
    let anchor = pair(d, l[1].id()?, "CARTESIAN_POINT")?;
    let v = d.args(l[2].id()?, "VECTOR", 3)?;
    let dir = pair(d, v[1].id()?, "DIRECTION")?;
    let delta = [end[0] - start[0], end[1] - start[1]];
    let axis = if delta[0] > 0. && delta[1] == 0. {
        0
    } else if delta[1] > 0. && delta[0] == 0. {
        1
    } else {
        return Err(err(
            "swept chart line must be positive horizontal or vertical",
        ));
    };
    check(
        start == anchor && dir[axis] > 0. && dir[1 - axis] == 0.,
        "swept chart endpoints disagree with their line basis",
    )?;
    Ok((start, end))
}
pub(super) fn put_trimmed_line(w: &mut Writer, basis: u64, start: u64, end: u64) -> u64 {
    w.put(format!(
        "TRIMMED_CURVE('',#{basis},(#{start}),(#{end}),.T.,.CARTESIAN.)"
    ))
}
pub(super) fn put_chart_line(w: &mut Writer, start: [f64; 2], end: [f64; 2]) -> R<u64> {
    let du = end[0] - start[0];
    let dv = end[1] - start[1];
    check(
        start.into_iter().chain(end).all(f64::is_finite)
            && ((du > 0. && dv == 0.) || (dv > 0. && du == 0.)),
        "unsupported swept chart segment",
    )?;
    let p = w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(start[0]),
        real(start[1])
    ));
    let q = w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(end[0]),
        real(end[1])
    ));
    let dir = w.put(if du > 0. {
        "DIRECTION('',(1.,0.))"
    } else {
        "DIRECTION('',(0.,1.))"
    });
    let v = w.put(format!("VECTOR('',#{dir},{})", real(du.max(dv))));
    let l = w.put(format!("LINE('',#{p},#{v})"));
    Ok(put_trimmed_line(w, l, p, q))
}
pub(super) fn normal_quarter(angles: ParameterRange, frame: Plane, delta: Vec3) -> R<f64> {
    let height = delta.dot(frame.normal);
    check(
        angles.min == 0.
            && angles.max == std::f64::consts::FRAC_PI_2
            && height.is_finite()
            && height > 0.
            && delta == frame.normal * height,
        "swept STEP profile admits only a nonperiodic outward normal quarter-circle",
    )?;
    Ok(height)
}
// The swept surface inherits the principal U domain of its STEP CIRCLE.
// A native hole wall can instead use the unique reflected signed chart.
// The extrusion vector disambiguates the two, not names or edge order.
pub(super) fn reflected_chart(d: &Data, id: u64, scale: f64, d_void: bool) -> R<bool> {
    let a = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let c = d.args(a[1].id()?, "CIRCLE", 3)?;
    let frame = d.frame(c[1].id()?, scale)?;
    let v = d.args(a[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?.normalize();
    if d_void {
        let normal_height = dir.dot(frame.normal) * (v[2].real()? * scale);
        check(
            normal_height.is_finite() && normal_height.abs() > 1e-9,
            "D slab extrusion does not separate the caps",
        )?;
        Ok(normal_height < 0.)
    } else if dir == frame.normal {
        Ok(false)
    } else if dir == frame.normal * -1. {
        Ok(true)
    } else {
        Err(err("expected normal or reflected normal extrusion"))
    }
}
pub(super) fn native_chart_u(x: f64, reflected: bool) -> R<f64> {
    // Validate the literal value BEFORE conversion. Shifting a nearby
    // value can erase a small discrepancy or conflate opposite cut rails.
    use std::f64::consts::PI;
    if x == 0. {
        Ok(if reflected { -TURN } else { 0. })
    } else if x == PI {
        Ok(if reflected { -PI } else { PI })
    } else if x == TURN {
        Ok(if reflected { -0.0 } else { TURN })
    } else {
        Err(err("nonprincipal or off-corner round-void wall coordinate"))
    }
}
// Only these four literal chart intervals are admitted for a two-wall
// circular hole. A guessed modulo shift would hide a cut in the UV loop.
pub(super) fn principal_half(range: ParameterRange) -> R<ParameterRange> {
    use std::f64::consts::PI;
    let (a, b) = (range.min, range.max);
    if (a, b) == (-TURN, -PI) || (a, b) == (0., PI) {
        Ok(ParameterRange { min: 0., max: PI })
    } else if (a, b) == (-PI, 0.) || (a, b) == (PI, TURN) {
        Ok(ParameterRange { min: PI, max: TURN })
    } else {
        Err(err(
            "expected an explicit principal or mirrored semicircle chart",
        ))
    }
}
// Cardinal endpoints have one literal spelling in an admitted quarter
// chart; table lookup must happen before any arithmetic could erase a
// perturbed endpoint. STEP CIRCLE never uses the reflected negative domain.
pub(super) const STEP_QUARTER_GRID: [f64; 5] = [
    0.,
    std::f64::consts::FRAC_PI_2,
    std::f64::consts::PI,
    3. * std::f64::consts::FRAC_PI_2,
    TURN,
];
pub(super) const REFLECTED_QUARTER_GRID: [f64; 5] = [
    -TURN,
    -3. * std::f64::consts::FRAC_PI_2,
    -std::f64::consts::PI,
    -std::f64::consts::FRAC_PI_2,
    -0.,
];
pub(super) fn principal_quarter(range: ParameterRange) -> R<ParameterRange> {
    for (i, principal) in STEP_QUARTER_GRID.windows(2).enumerate() {
        if [range.min, range.max] == principal
            || [range.min, range.max] == REFLECTED_QUARTER_GRID[i..=i + 1]
        {
            return Ok(ParameterRange {
                min: principal[0],
                max: principal[1],
            });
        }
    }
    Err(err("expected a cardinal quarter-circle interval"))
}
pub(super) fn native_quarter_chart_u(x: f64, reflected: bool) -> R<f64> {
    let k = STEP_QUARTER_GRID
        .iter()
        .position(|&v| v == x)
        .ok_or_else(|| err("nonprincipal or noncardinal rounded-void chart coordinate"))?;
    Ok(if reflected {
        REFLECTED_QUARTER_GRID[k]
    } else {
        STEP_QUARTER_GRID[k]
    })
}

pub(super) fn swept_support(
    d: &Data,
    id: u64,
    scale: f64,
    round_void: bool,
    rounded_void: bool,
    d_void: bool,
    uv: impl Iterator<Item = ([f64; 2], [f64; 2])>,
) -> R<Surface3D> {
    let a = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let circle = d.args(a[1].id()?, "CIRCLE", 3)?;
    let frame = d.frame(circle[1].id()?, scale)?;
    let radius = circle[2].real()? * scale;
    let vec = d.args(a[2].id()?, "VECTOR", 3)?;
    let mag = vec[2].real()? * scale;
    check(
        radius.is_finite() && radius > 0. && mag.is_finite() && mag > 0.,
        "invalid extruded circle radius or magnitude",
    )?;
    let dir = d.triple(vec[1].id()?, "DIRECTION")?.normalize();
    // The source vector direction and magnitude are both authoritative; no
    // inference from the millimetre model coordinates or a cylindrical axis.
    let displacement = dir * mag;
    let mut sides = Vec::with_capacity(4);
    for side in uv {
        check(sides.len() < 4, "surplus swept chart sides")?;
        sides.push(side);
    }
    let angles = if round_void || rounded_void {
        // Derive the literal parameter interval from the horizontal trace,
        // including the signed branch of the U chart. Full endpoints and
        // UV side ownership, not phase guessed from an edge, close this chart.
        let &(p, q) = sides
            .iter()
            .find(|(p, q)| p[1] == 0. && q[1] == 0.)
            .ok_or_else(|| err("missing bottom edge of swept circular arc"))?;
        let angles = ParameterRange {
            min: p[0],
            max: q[0],
        };
        if rounded_void {
            principal_quarter(angles)?;
        } else {
            principal_half(angles)?;
        }
        let expected = if angles.min < 0. {
            frame.normal * -1.
        } else {
            frame.normal
        };
        check(
            if d_void {
                displacement.dot(expected) > 1e-9
            } else {
                dir == expected
            },
            "extrusion vector disagrees with signed circular arc chart",
        )?;
        angles
    } else {
        let angles = ParameterRange {
            min: 0.,
            max: std::f64::consts::FRAC_PI_2,
        };
        normal_quarter(angles, frame, displacement)?;
        check(
            dir == frame.normal,
            "skew or reversed extrusion unsupported",
        )?;
        angles
    };
    let mut flags = [false; 4];
    let (u, w) = (angles.min, angles.max);
    let allowed = [
        ([u, 0.], [w, 0.]),
        ([w, 0.], [w, 1.]),
        ([u, 1.], [w, 1.]),
        ([u, 0.], [u, 1.]),
    ];
    for p in sides {
        let k = allowed
            .iter()
            .position(|x| *x == p)
            .ok_or_else(|| err("explicit swept chart is not a closed parameter rectangle"))?;
        check(!flags[k], "duplicate swept chart side")?;
        flags[k] = true;
    }
    check(flags.into_iter().all(|f| f), "incomplete swept chart")?;
    Ok(Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles,
        },
        displacement,
    })
}

pub(super) fn parametric_item(d: &Data, id: u64) -> R<u64> {
    let rep = d.args(id, "DEFINITIONAL_REPRESENTATION", 3)?;
    let items = rep[1].refs()?;
    check(
        items.len() == 1,
        "pcurve representation requires a single 2D curve",
    )?;
    let ctx = d.get(rep[2].id()?)?.list()?;
    check(
        ctx.len() == 3,
        "ambiguous dimensional or unit context for trim",
    )?;
    for a in parts(ctx, "REPRESENTATION_CONTEXT", 2)? {
        a.string()?;
    }
    parts(ctx, "PARAMETRIC_REPRESENTATION_CONTEXT", 0)?;
    check(
        parts(ctx, "GEOMETRIC_REPRESENTATION_CONTEXT", 1)?[0].atom()? == "2",
        "expected 2D parametric context",
    )?;
    Ok(items[0])
}

pub(super) fn read_pcurve(d: &Data, id: u64, scale: f64, panels: &BTreeSet<u64>) -> R<(u64, StepTrim2d)> {
    let pc = d.args(id, "PCURVE", 3)?;
    let surf = pc[1].id()?;
    if panels.contains(&surf) {
        return Ok((
            surf,
            panel_strip::read_iso(d, parametric_item(d, pc[2].id()?)?)?,
        ));
    }
    let surf_kind = d.get(surf)?;
    let conical = surf_kind.is("CONICAL_SURFACE");
    check(
        surf_kind.is("PLANE")
            || surf_kind.is("CYLINDRICAL_SURFACE")
            || conical
            || surf_kind.is("SURFACE_OF_LINEAR_EXTRUSION"),
        "unsupported explicit chart support",
    )?;
    let item = parametric_item(d, pc[2].id()?)?;
    let cv = d.get(item)?;
    let result = if surf_kind.is("CYLINDRICAL_SURFACE") || conical {
        if conical {
            let support = d.args(surf, "CONICAL_SURFACE", 4)?;
            let slope = support[3].real()?;
            check(
                support[2].real()? == 0. && slope > 0. && slope < std::f64::consts::FRAC_PI_2,
                "conical pcurve requires an apex-based cone with a finite positive semi-angle",
            )?;
        }
        let a = cv.args("LINE", 3)?;
        let [u, v] = pair(d, a[1].id()?, "CARTESIAN_POINT")?;
        let vector = d.args(a[2].id()?, "VECTOR", 3)?;
        let speed = vector[2].real()?;
        if conical {
            // The only conical use is .CURVE_3D. with an unbounded UV
            // support line. A positive speed fixes sense, not its locus.
            check(
                speed.is_finite() && speed > 0.,
                "conical pcurve needs finite positive speed",
            )?;
        } else {
            check(
                speed == 1.,
                "cylindrical pcurve requires native positive unit parameter speed",
            )?;
        }
        let q = pair(d, vector[1].id()?, "DIRECTION")?;
        let axis = if q[0] > 0. && q[1] == 0. {
            0
        } else if q[1] > 0. && q[0] == 0. {
            1
        } else {
            return Err(err(if conical {
                "expected axis-aligned positive conical pcurve"
            } else {
                "expected axis-aligned positive cylindrical pcurve"
            }));
        };
        if conical {
            // ISO 10303-42 V is axial length: P = C + V*n +
            // V*tan(semi_angle)*(cos(U)*x + sin(U)*y) at the apex.
            // Do not substitute length along the inclined generatrix.
            StepTrim2d::ConeLine {
                anchor: [u, v * scale],
                axis,
            }
        } else {
            StepTrim2d::CylinderLine {
                anchor: [u, v * scale],
                axis,
            }
        }
    } else if surf_kind.is("SURFACE_OF_LINEAR_EXTRUSION") {
        // U is radians and V is a dimensionless displacement multiplier.
        let (start, end) = chart_line(d, item)?;
        StepTrim2d::SweepLine { start, end }
    } else if cv.is("CIRCLE") {
        let (center, radius) = chart_circle(d, item, scale)?;
        StepTrim2d::PlanarCircle { center, radius }
    } else if cv.is("TRIMMED_CURVE") {
        let (basis, angles, reverse_basis) = directed_arc(d, item)?;
        let (center, radius) = chart_circle(d, basis, scale)?;
        StepTrim2d::FiniteArc {
            center,
            radius,
            angles,
            reverse_basis,
        }
    } else {
        StepTrim2d::Spline(spline_curve(d, item, scale, true)?)
    };
    Ok((surf, result))
}
// Permits only final-digit exchange quantization in length fields; the shared
// validator independently checks the full geometric lift with its metre tolerance.
pub(super) fn chart_length_close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 64. * f64::EPSILON * a.abs().max(b.abs()).max(1.)
}
pub(super) fn analytic_trim_matches(
    actual: &StepTrim2d,
    expected: &PCurve2D,
    e: &Edge,
    s: &Surface3D,
    dir: Orientation,
) -> bool {
    match (actual, expected, &e.curve, s) {
        (
            StepTrim2d::CylinderLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Circle { .. },
            Surface3D::Cylinder { radius, .. },
        ) if *axis == 0 && start[1] == end[1] => {
            let p = if dir == Orientation::Forward {
                start
            } else {
                end
            };
            // Bound angle both in radians and in physical units. STEP
            // decimal rounding of a full turn is accepted, not chart shifts.
            (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
        }
        (
            StepTrim2d::CylinderLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Line { .. },
            Surface3D::Cylinder { radius, .. },
        ) if *axis == 1 && start[0] == end[0] => {
            let (p, q) = if dir == Orientation::Forward {
                (start, end)
            } else {
                (end, start)
            };
            q[1] > p[1]
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
                && e.domain == UNIT
        }
        (
            StepTrim2d::ConeLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Circle { .. },
            Surface3D::Cone { semi_angle, .. },
        ) if *axis == 0 && start[1] == end[1] => {
            let p = if dir == Orientation::Forward {
                start
            } else {
                end
            };
            let slope = semi_angle.tan();
            let radius = p[1] * slope;
            let du = (anchor[0] - p[0]).abs().next_up();
            let dv = (anchor[1] - p[1]).abs().next_up();
            // A constant V change shifts both the axial position and radius.
            // The sum of the separate distance bounds must fit the budget;
            // a shallow cone can amplify a final-digit axial discrepancy.
            let angular = (du * radius.next_up()).next_up();
            let slanted = (dv * (1. + slope.abs().next_up()).next_up()).next_up();
            radius.is_finite()
                && radius > 0.
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (angular + slanted).next_up() <= 1e-9
                && chart_length_close(anchor[1], p[1])
        }
        (
            StepTrim2d::ConeLine { anchor, axis },
            PCurve2D::Line { start, end, .. },
            Curve3D::Line { .. },
            Surface3D::Cone { semi_angle, .. },
        ) if *axis == 1 && start[0] == end[0] => {
            let (p, q) = if dir == Orientation::Forward {
                (start, end)
            } else {
                (end, start)
            };
            // U agreement must hold at the largest radius, not just
            // at the coincident apex where every meridian meets.
            let radius = q[1] * semi_angle.tan();
            p[1] == 0.
                && q[1] > p[1]
                && radius.is_finite()
                && radius > 0.
                && (anchor[0] - p[0]).abs() <= 1e-11
                && (anchor[0] - p[0]).abs() * radius <= 1e-9
                && chart_length_close(anchor[1], p[1])
                && e.domain == UNIT
        }
        (
            StepTrim2d::PlanarCircle { center, radius: r },
            PCurve2D::Arc {
                center: c,
                radius: r0,
                ..
            },
            Curve3D::Circle { .. },
            Surface3D::Plane { .. },
        ) => {
            r.is_finite()
                && *r > 0.
                && c.iter()
                    .zip(center)
                    .all(|(a, b)| chart_length_close(*a, *b))
                && chart_length_close(*r, *r0)
        }
        _ => false,
    }
}

// ISO 10303-42 surface_curve carries curves in edge-forward sense; an
// ORIENTED_EDGE supplies the coedge sense. In the admitted planar profile,
// sharing the same positive rational basis makes the maximum lifted control
// residual an upper bound on the geometric disagreement over the entire trim.
pub(super) fn authored_trim(
    pc: &crate::NurbsCurve,
    edge: &Edge,
    s: &Surface3D,
    orientation: Orientation,
) -> R<PCurve2D> {
    let (Surface3D::Plane { frame }, Curve3D::NurbsCurve { curve }) = (s, &edge.curve) else {
        return Err(err("explicit pcurve on unsupported edge or support"));
    };
    check(
        curve.degree == pc.degree
            && curve.knots == pc.knots
            && curve.control_points.len() == pc.control_points.len(),
        "pcurve and model spline use different bases",
    )?;
    let (lo, hi) = pc.domain();
    check(
        !pc.closed
            && pc.knots.iter().take(pc.degree + 1).all(|x| *x == lo)
            && pc.knots.iter().rev().take(pc.degree + 1).all(|x| *x == hi),
        "explicit pcurve requires clamped full edge domain",
    )?;
    for (p, q) in curve.control_points.iter().zip(&pc.control_points) {
        check(
            p.weight == q.weight && frame.point_at(q.pos.x, q.pos.y).distance(p.pos) <= 1e-9,
            "pcurve does not match model spline over full control net",
        )?;
    }
    let c = if orientation == Orientation::Forward {
        pc.clone()
    } else {
        pc.reverse()
    };
    c.validate()?;
    Ok(PCurve2D::NurbsCurve {
        degree: c.degree,
        knots: c.knots,
        domain: edge.domain,
        control_points: c
            .control_points
            .iter()
            .map(|q| WeightedUv {
                position: [q.pos.x, q.pos.y],
                weight: q.weight,
            })
            .collect(),
    })
}
// Only these two complete half-turns have an unambiguous inverse to the
// principal STEP angles on the reflected circle frame of our round hole.
// Do not recover signed charts by unconditionally reducing modulo a turn.
pub(super) fn hole_principal(u: ParameterRange) -> Option<ParameterRange> {
    let pi = std::f64::consts::PI;
    if u.min == -TURN && u.max == -pi {
        Some(ParameterRange { min: 0., max: pi })
    } else if u.min == -pi && u.max == 0. {
        Some(ParameterRange { min: pi, max: TURN })
    } else {
        None
    }
}

// STEP points can differ from the endpoints of an explicitly bounded curve
// within the model uncertainty. This profile uses the same metre threshold
// as our emitted STEP geometric context, not the broader shell tolerance.
pub(super) const ROUNDED_CAP_ENDPOINT_GAP: f64 = 1e-12;

// The cap's standard 2D circle frame and the 3D circle frame have opposite
// Y axes. Native cap parameters therefore negate (and reverse) the signed
// model interval; checking only antipodal endpoints would admit a wrong half.
pub(super) fn reflected_void_cap_trim(
    center: [f64; 2],
    radius: f64,
    angles: ParameterRange,
    e: &Edge,
    s: &Surface3D,
    o: Orientation,
    rounded_void: bool,
) -> R<PCurve2D> {
    let (
        Surface3D::Plane { frame },
        Curve3D::Arc {
            frame: c,
            radius: r,
            angles: u,
        },
    ) = (s, &e.curve)
    else {
        return Err(err(
            "hole cap requires a planar face and finite circular edge",
        ));
    };
    let reflected = if rounded_void {
        u.min < 0. && principal_quarter(*u).is_ok()
    } else {
        hole_principal(*u).is_some()
    };
    check(
        reflected
            && *u == e.domain
            && angles.min == -u.max
            && angles.max == -u.min
            && frame.x_axis == c.x_axis
            && frame.y_axis * -1. == c.y_axis
            && frame.normal * -1. == c.normal
            && radius == *r
            && center == projected(*frame, c.origin)?,
        "hole cap trim disagrees with lifted model arc phase or radius",
    )?;
    Ok(PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed: o == Orientation::Forward,
    })
}

// An AXIS2_PLACEMENT has no stored Y axis: reading it reconstructs an
// orthonormal X/Y pair by cross products. The sign bit of a zero X component
// can consequently change although the direction is identical. Emit one
// spelling for zero in those direction ratios for a stable STEP document.
pub(super) fn arc_axis(w: &mut Writer, mut f: Plane, round_void: bool) -> R<u64> {
    if round_void {
        let zero = |v| if v == 0. { 0. } else { v };
        f.x_axis = Vec3::new(zero(f.x_axis.x), zero(f.x_axis.y), zero(f.x_axis.z));
    }
    w.axis(f)
}

pub(super) fn surface_entity(
    w: &mut Writer,
    s: &Surface3D,
    round_void: bool,
    rounded_void: bool,
    d_void: bool,
) -> R<u64> {
    if let Surface3D::NurbsSurface { surface } = s {
        return spline_entity(w, surface);
    }
    if let Surface3D::ExtrudedSurface {
        profile,
        displacement,
    } = s
    {
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = profile
        else {
            return Err(err("normal wedge requires actual analytic ARC profile"));
        };
        let reflected =
            (round_void && hole_principal(*angles).is_some()) || (rounded_void && angles.min < 0.);
        let dir = if reflected {
            frame.normal * -1.
        } else {
            frame.normal
        };
        let (direction, magnitude) = if d_void && *displacement != dir * displacement.dot(dir) {
            principal_half(*angles)?;
            let h = displacement.dot(dir);
            let mag = displacement.length();
            check(
                h.is_finite() && h > 1e-9 && mag.is_finite() && mag > 0.,
                "D slab displacement cannot be represented by a finite swept vector",
            )?;
            let ratios = Vec3::new(
                displacement.x / mag,
                displacement.y / mag,
                displacement.z / mag,
            );
            check(
                ratios.normalize() * mag == *displacement,
                "STEP D slab swept vector would change its authored displacement",
            )?;
            (ratios, mag)
        } else if round_void || rounded_void {
            if rounded_void {
                principal_quarter(*angles)?;
            } else {
                let pi = std::f64::consts::PI;
                check(
                    reflected
                        || ((angles.min == 0. && angles.max == pi)
                            || (angles.min == pi && angles.max == TURN)),
                    "unsupported through-hole sweep angle",
                )?;
            }
            let h = displacement.dot(dir);
            check(
                h.is_finite() && h > 0. && *displacement == dir * h,
                "hole side must be a normal extrusion",
            )?;
            (dir, h)
        } else {
            (dir, normal_quarter(*angles, *frame, *displacement)?)
        };
        check(
            radius.is_finite() && *radius > 0.,
            "invalid swept-circle radius",
        )?;
        let ax = arc_axis(w, *frame, round_void || rounded_void)?;
        let circle = w.put(format!("CIRCLE('',#{ax},{})", real(*radius)));
        let dir = w.triple("DIRECTION", direction)?;
        let vector = w.put(format!("VECTOR('',#{dir},{})", real(magnitude)));
        return Ok(w.put(format!(
            "SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#{vector})"
        )));
    }
    let (frame, kind, params) = match s {
        Surface3D::Plane { frame } => (*frame, "PLANE", String::new()),
        Surface3D::Cylinder { frame, radius } => {
            (*frame, "CYLINDRICAL_SURFACE", format!(",{}", real(*radius)))
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => (
            *apex_frame,
            "CONICAL_SURFACE",
            format!(",0.,{}", real(*semi_angle)),
        ),
        Surface3D::Sphere { frame, radius } => {
            (*frame, "SPHERICAL_SURFACE", format!(",{}", real(*radius)))
        }
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } => (
            *frame,
            "TOROIDAL_SURFACE",
            format!(",{},{}", real(*major_radius), real(*minor_radius)),
        ),
        _ => return Err(err("unsupported supporting surface")),
    };
    let ax = w.axis(frame)?;
    Ok(w.put(format!("{kind}('',#{ax}{params})")))
}

