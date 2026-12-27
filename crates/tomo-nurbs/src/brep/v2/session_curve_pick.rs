//! Resolve a pointer choice in the supplied construction plane. Cursor math
//! chooses an interval, endpoint or side only: no sampled coordinate is ever
//! used as a Trim/Extend intersection or as a fitted output control point.
use super::*;
#[path = "session_curve_pick_graph.rs"]
mod graph;

type P = [f64; 2];

fn finite(p: P) -> Result<()> {
    if p.into_iter().all(f64::is_finite) {
        Ok(())
    } else {
        Err(invalid("nonfinite chart pick"))
    }
}
fn delta(b: P, a: P) -> P {
    [b[0] - a[0], b[1] - a[1]]
}
fn length(v: P) -> f64 {
    v[0].hypot(v[1])
}
fn projected(start: P, end: P, pick: P) -> Result<(f64, f64, f64)> {
    let v = delta(end, start);
    let len = length(v);
    let u = [v[0] / len, v[1] / len];
    let q = delta(pick, start);
    let along = q[0] * u[0] + q[1] * u[1];
    let side = u[0] * q[1] - u[1] * q[0];
    let t = along / len;
    let dist = length([along - along.clamp(0., len), side]);
    if !len.is_finite() || len <= 0. || !t.is_finite() || !side.is_finite() || !dist.is_finite() {
        return Err(invalid("cannot resolve finite source projection"));
    }
    Ok((t, side, dist))
}
fn angle(center: P, pick: P) -> Result<f64> {
    let d = delta(pick, center);
    if d == [0., 0.] || !d.iter().all(|v| v.is_finite()) {
        return Err(invalid("circular pick has no unique direction"));
    }
    Ok(d[1].atan2(d[0]).rem_euclid(TAU))
}
fn pick_parameter(c: Curve2D, pick: P) -> Result<f64> {
    match c {
        Curve2D::Line { start, end } => Ok(projected(start, end, pick)?.0),
        Curve2D::Arc { center, .. } | Curve2D::Circle { center, .. } => angle(center, pick),
    }
}
/// Exact side of a native directed line in the certified chart; no normalized direction or cutoff.
fn directed_side(start: P, end: P, pick: P) -> Result<i8> {
    use crate::brep::v2::projection::Dyadic as D;
    finite(pick)?;
    let d = D::from_f64;
    let x = d(start[0])?;
    let y = d(start[1])?;
    let dx = d(end[0])?.sub(x)?;
    let dy = d(end[1])?.sub(y)?;
    let qx = d(pick[0])?.sub(x)?;
    let qy = d(pick[1])?.sub(y)?;
    Ok(dx.mul(qy)?.sub(dy.mul(qx)?)?.significand.signum() as i8)
}
fn conic_pick(frame: KernelLocalPlaneV2, source: &Plane, pick: P) -> Result<(f64, RigidPlacement, P, f64)> {
    let sense = conic_sense(frame, source)?;
    let plane = rigid_plane(frame)?;
    let center = plane.local_point(source.origin).map_err(|_| invalid("unrepresentable circular pick"))?;
    let q = delta(pick, [center.x, center.y]);
    let radial = length(q);
    if !radial.is_finite() {
        return Err(invalid("nonfinite circular pick"));
    }
    Ok((sense, plane, q, radial))
}

fn conic_side(sense: f64, radius: f64, radial: f64) -> i8 {
    let difference = (radius - radial) * sense;
    if difference.abs() <= GEOMETRY_TOLERANCE { 0 } else { difference.signum() as i8 }
}

impl KernelSessionV2 {
    fn native_offset_side(&self, source: &EntityIdV2, frame: KernelLocalPlaneV2, pick: P) -> Result<i8> {
        match self.entity(source) {
            Some(KernelEntityV2::Curve { curve: Curve3D::Line { start, end }, .. }) => {
                let chart = UnaryChart::for_line(frame, *start, *end)?;
                directed_side(chart.project(*start)?, chart.project(*end)?, chart.pick(pick))
            }
            Some(KernelEntityV2::Curve {
                curve: Curve3D::Circle { frame: source_frame, radius }
                    | Curve3D::Arc { frame: source_frame, radius, .. }, ..
            }) => {
                let (sense, _, _, radial) = conic_pick(frame, source_frame, pick)?;
                Ok(conic_side(sense, *radius, radial))
            }
            _ => Err(unsupported("offset side certificate requires a native line, circle or arc")),
        }
    }
    pub(in crate::brep::v2::session) fn freeze_offset_side(&self, cmd: &KernelCommandV2) -> Option<OffsetPairSideWitness> {
        let KernelCommandV2::CurveEdit { edits } = cmd else { return None };
        let [KernelCurveEditV2::OffsetPicked { curve, chart, pick, distance: Some(d), both_sides: true, .. }] =
            edits.as_slice() else { return None };
        if !d.is_finite() || *d <= 0. { return None; }
        let sign = self.native_offset_side(curve, *chart, *pick).ok()?;
        (sign != 0).then(|| OffsetPairSideWitness { source: curve.clone(), chart: *chart, sign })
    }

    /// Read-only; CAS lease matching rejects cancelled/replaced, foreign or stale generations.
    pub fn query_offset_preview_side(&self, lease: &PreviewLeaseV2, source: &EntityIdV2, pick: P) -> Result<OffsetPreviewSideV2> {
        use OffsetPreviewSideV2::*;
        let Some(cert) = &self.match_preview(lease)?.offset_side else { return Ok(Unknown); };
        if &cert.source != source { return Ok(Unknown); }
        Ok(match self.native_offset_side(source, cert.chart, pick) {
            Ok(0) => Zero,
            Ok(s) if s == cert.sign => Same,
            Ok(_) => Opposite,
            Err(_) => Unknown,
        })
    }
}
fn signed_side(curves: &[Curve2D], pick: P) -> Result<f64> {
    if let [Curve2D::Line { start, end }] = curves {
        return match directed_side(*start, *end, pick)? {
            1 => Ok(1.),
            -1 => Ok(-1.),
            _ => Err(invalid("side pick lies on source")),
        };
    }
    let mut best: Option<(f64, f64)> = None;
    let mut ambiguous = false;
    for &c in curves {
        let (dist, side) = match c {
            Curve2D::Line { start, end } => {
                let (_, s, d) = projected(start, end, pick)?;
                (d, s)
            }
            Curve2D::Arc {
                center,
                radius,
                sense,
                ..
            }
            | Curve2D::Circle {
                center,
                radius,
                sense,
            } => {
                let radial = radius - length(delta(pick, center));
                (
                    radial.abs(),
                    if sense == CurveSense2D::Forward {
                        radial
                    } else {
                        -radial
                    },
                )
            }
        };
        if !dist.is_finite() || !side.is_finite() {
            return Err(invalid("nonfinite offset side"));
        }
        match best {
            Some((d, s)) if dist == d => {
                ambiguous |= s.signum() != side.signum() || side == 0.;
            }
            Some((d, _)) if dist > d => (),
            _ => {
                best = Some((dist, side));
                ambiguous = false;
            }
        }
    }
    match best {
        Some((_, s)) if !ambiguous && s != 0. => Ok(s.signum()),
        _ => Err(invalid(
            "side pick lies on source or has conflicting nearest sides",
        )),
    }
}
impl Staged<'_> {
    fn primitive_pick_source(&self, id: &EntityIdV2, chart: &Chart) -> Result<Curve2D> {
        match chart.planar(self.source(id)?)? {
            ExactCurve2D::Primitive(p) => Ok(p),
            _ => Err(unsupported(
                "pick editing requires a certified line, arc or circle",
            )),
        }
    }
    pub(super) fn trim_picked(
        &mut self,
        id: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        frame: KernelLocalPlaneV2,
        picks: Vec<P>,
        world_picks: Vec<Vec3>,
        prefix: EntityIdV2,
    ) -> Result<()> {
        if cutters.contains(&id) {
            return Err(invalid("target cannot be a cutter"));
        }
        if picks.len() > LIMIT {
            return Err(invalid("expected at most 256 trim picks"));
        }
        if !world_picks.is_empty() && world_picks.len() != picks.len() {
            return Err(invalid("expected one world point per trim pick"));
        }
        valid_id(&prefix.0, "trim output prefix")?;
        use super::super::replacement::{ordinary_closed_linear, trim_analytic, trim_closed_linear};
        let linked = self.pick_row(&id)?.cloned();
        for cutter in &cutters {
            self.pick_row(cutter)?;
        }
        let source = self.source(&id)?;
        let closed_linear = ordinary_closed_linear(source);
        let (outputs, keep_id) = match self.trim_charted(&id, &cutters, frame, &picks, &world_picks) {
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
                if closed_linear.is_some() || matches!(source, Curve3D::Arc { .. } | Curve3D::Circle { .. }) =>
            {
                if !(1..=LIMIT).contains(&cutters.len()) || cutters.iter().collect::<BTreeSet<_>>().len() != cutters.len() {
                    return Err(invalid("expected a nonempty list of distinct cutters"));
                }
                let knives = cutters.iter().map(|c| self.source(c)).collect::<Result<Vec<_>>>()?;
                if let Some(polyline) = closed_linear {
                    (trim_closed_linear(polyline, &knives, frame, &picks, &world_picks)?, true)
                } else {
                    (trim_analytic(source, &knives, frame, &picks, &world_picks)?, false)
                }
            }
            other => (other?, false),
        };
        let mut outputs = outputs.into_iter();
        if linked.is_some() && (!keep_id || outputs.len() == 0) {
            let src = self.retire_linked_pick(&id)?;
            for (i, part) in outputs.enumerate() {
                let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
                self.create(out.clone(), part)?;
                self.add_linked_pick(&src, out, true)?;
            }
            return Ok(());
        }
        let Some(first) = outputs.next() else {
            self.claim(&id)?;
            let before = self
                .session
                .entities
                .get(&id)
                .cloned()
                .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
            self.records.push(RecordDelta {
                id,
                before: Some(before),
                after: None,
            });
            return Ok(());
        };
        self.replace(id, first)?;
        for (i, part) in outputs.enumerate() {
            let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
            self.create(out.clone(), part)?;
            if let Some(src) = &linked {
                self.add_linked_pick(src, out, true)?;
            }
        }
        Ok(())
    }

    fn trim_charted(
        &self,
        id: &EntityIdV2,
        cutters: &[EntityIdV2],
        frame: KernelLocalPlaneV2,
        picks: &[P],
        world_picks: &[Vec3],
    ) -> Result<Vec<Curve3D>> {
        let chart = Chart::new(frame)?;
        let c = self.primitive_pick_source(id, &chart)?;
        let split = split_by_cutters_2d(&c.into(), &self.chain(cutters, &chart)?)?;
        let projected;
        let picks = if world_picks.is_empty() {
            picks
        } else {
            let placement = rigid_plane(frame)?;
            projected = world_picks.iter().map(|p| {
                let p = placement.local_point(*p).map_err(BrepV2Error::from)?;
                Ok([p.x, p.y])
            }).collect::<Result<Vec<_>>>()?;
            &projected
        };
        let mut discarded = BTreeSet::new();
        for &p in picks {
            finite(p)?;
            let t = pick_parameter(c, p)?;
            // Reject cursor choices numerically indistinguishable from a
            // split node; no cursor coordinate alters the analytic result.
            let mut selected = None;
            for (i, part) in split.iter().enumerate() {
                let q = if matches!(c, Curve2D::Circle { .. }) && part.to > TAU && t < part.from {
                    t + TAU
                } else {
                    t
                };
                let guard =
                    8. * f64::EPSILON * q.abs().max(part.from.abs()).max(part.to.abs()).max(1.);
                if (q - part.from).abs() <= guard || (q - part.to).abs() <= guard {
                    return Err(invalid("ambiguous pick at split node"));
                }
                if part.from < q && q < part.to && selected.replace(i).is_some() {
                    return Err(invalid("ambiguous overlapping trim intervals"));
                }
            }
            discarded.insert(selected.ok_or_else(|| invalid("pick outside the trimmed source"))?);
        }
        split.into_iter()
            .enumerate()
            .filter(|(i, _)| !discarded.contains(i))
            .flat_map(|(_, part)| part.curves)
            .map(|part| chart.spatial(part.into()))
            .collect()
    }

    pub(super) fn offset_picked(
        &mut self,
        id: EntityIdV2,
        frame: KernelLocalPlaneV2,
        pick: P,
        distance: Option<f64>,
        both_sides: bool,
        prefix: EntityIdV2,
    ) -> Result<()> {
        use crate::brep::v2::curve_2d::{offset_curve_2d, offset_extensions::offset_through_point_2d};
        finite(pick)?;
        valid_id(&prefix.0, "offset output prefix")?;
        let linked = self.pick_row(&id)?.cloned();
        let source = self.source(&id)?;
        if distance.is_some_and(|d| !d.is_finite() || d <= 0.) {
            return Err(invalid("expected positive offset distance or ThroughPoint"));
        }
        let output = if let Curve3D::Line { start, end } = *source {
            let chart = UnaryChart::for_line(frame, start, end)?;
            let line = chart.line(start, end)?;
            let Curve2D::Line { start, end } = line else { unreachable!("unary line solver") };
            let pick = chart.pick(pick);
            let sign = directed_side(start, end, pick)?;
            if sign == 0 { return Err(invalid("side pick lies on source")); }
            let apply = |d| chart.spatial_line(offset_curve_2d(line, d)?);
            match (both_sides, distance) {
                (true, Some(d)) => vec![apply(d)?, apply(-d)?],
                (true, None) => return Err(invalid("BothSides requires a positive fixed distance")),
                (false, Some(d)) => vec![apply(d * f64::from(sign))?],
                (false, None) => {
                    let out = if let Ok(exact) = offset_through_point_2d(line, pick) {
                        chart.spatial_line(exact)?
                    } else {
                        let (t, side, _) = projected(start, end, pick)?;
                        if !(0. ..=1.).contains(&t) {
                            return Err(invalid("through-point foot lies outside finite rail"));
                        }
                        if side.abs() <= GEOMETRY_TOLERANCE {
                            return Err(invalid("through-point offset is below model tolerance"));
                        }
                        apply(side)?
                    };
                    vec![out]
                }
            }
        } else if let Curve3D::Circle { frame: source_frame, radius }
                    | Curve3D::Arc { frame: source_frame, radius, .. } = *source {
            let (sense, plane, q, radial) = conic_pick(frame, &source_frame, pick)?;
            if conic_side(sense, radius, radial) == 0 {
                return Err(invalid("side pick lies on source"));
            }
            let at_radius = |next| {
                if next == radius { return Err(unsupported("offset radius change is not representable")); }
                conic_with_radius(source, next)
            };
            if both_sides {
                let d = distance.ok_or_else(|| invalid("BothSides requires a positive fixed distance"))?;
                // Persistent IDs are in the source's left/right order,
                // independent of which side the pointer selects.
                vec![at_radius(radius - sense * d)?, at_radius(radius + sense * d)?]
            } else {
                if distance.is_none() {
                    if let Curve3D::Arc { angles, .. } = *source {
                        let chart = plane.frame();
                        let v = chart.x_axis * q[0] + chart.y_axis * q[1];
                        let x = v.dot(source_frame.x_axis);
                        let y = v.dot(source_frame.y_axis);
                        let (sin, cos) = angles.min.sin_cos();
                        let phase = (y * cos - x * sin).atan2(x * cos + y * sin);
                        let angular_tol = GEOMETRY_TOLERANCE / radius;
                        if phase.abs() > angular_tol && phase.rem_euclid(TAU) > angles.max - angles.min + angular_tol {
                            return Err(invalid("through-point outside authored arc interval"));
                        }
                    }
                }
                let next = distance.map_or(radial, |d| radius + d * (radial - radius).signum());
                vec![at_radius(next)?]
            }
        } else if both_sides {
            return Err(unsupported("picked BothSides requires a native line, circle or arc"));
        } else {
            let chart = Chart::new(frame)?;
            let closed = matches!(source, Curve3D::NurbsCurve { curve } if curve.closed);
            let cs = self.offset_primitives(std::slice::from_ref(&id), &chart, closed)?;
            let side = signed_side(&cs, pick)?;
            let out = match distance {
                Some(d) => offset_chain_2d(&cs, closed, side * d, OffsetCorner2D::Sharp)?,
                None => offset_chain_through_point_2d(&cs, closed, pick, OffsetCorner2D::Sharp)?,
            };
            vec![match out.as_slice() {
                [only] => chart.spatial((*only).into())?,
                _ => chart.line_chain(out.into_iter().map(Into::into).collect(), closed)?,
            }]
        };
        for (i, curve) in output.into_iter().enumerate() {
            let out = EntityIdV2(format!("{}:{}", prefix.0, i + 1));
            self.create(out.clone(), curve)?;
            if let Some(src) = &linked {
                self.add_linked_pick(src, out, false)?;
            }
        }
        Ok(())
    }
    pub(super) fn extend_picked(
        &mut self,
        id: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        frame: KernelLocalPlaneV2,
        pick: P,
        world_pick: Option<Vec3>,
    ) -> Result<()> {
        finite(pick)?;
        if cutters.contains(&id) {
            return Err(invalid("target cannot be a boundary"));
        }
        self.pick_row(&id)?;
        for boundary in &cutters {
            self.pick_row(boundary)?;
        }
        let source = self.source(&id)?;
        let out = match self.extend_charted(&id, &cutters, frame, pick, world_pick) {
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }))
                if matches!(source, Curve3D::Line { .. } | Curve3D::Arc { .. }) =>
            {
                if !(1..=LIMIT).contains(&cutters.len()) || cutters.iter().collect::<BTreeSet<_>>().len() != cutters.len() {
                    return Err(invalid("expected a nonempty list of distinct boundaries"));
                }
                let cutters = cutters.iter().map(|c| self.source(c)).collect::<Result<Vec<_>>>()?;
                super::super::replacement::extend_analytic(source, &cutters, frame, pick, world_pick)?
            }
            other => other?,
        };
        self.replace(id, out)
    }

    fn extend_charted(
        &self,
        id: &EntityIdV2,
        cutters: &[EntityIdV2],
        frame: KernelLocalPlaneV2,
        pick: P,
        world_pick: Option<Vec3>,
    ) -> Result<Curve3D> {
        let chart = Chart::new(frame)?;
        let c = self.primitive_pick_source(id, &chart)?;
        let pick = if let Some(world) = world_pick {
            let p = rigid_plane(frame)?.local_point(world).map_err(BrepV2Error::from)?;
            [p.x, p.y]
        } else {
            pick
        };
        let (start, end) = match c {
            Curve2D::Line { start, end } => (start, end),
            Curve2D::Arc {
                center,
                radius,
                min,
                max,
                sense,
            } => {
                let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                let (a, b) = (at(min), at(max));
                if sense == CurveSense2D::Forward {
                    (a, b)
                } else {
                    (b, a)
                }
            }
            _ => return Err(unsupported("a closed curve has no end to extend")),
        };
        let (a, b) = (length(delta(pick, start)), length(delta(pick, end)));
        if !a.is_finite() || !b.is_finite() || (a - b).abs() <= 8. * f64::EPSILON * a.max(b) {
            return Err(invalid("ambiguous endpoint: pick closer to one end"));
        }
        let end = if a < b {
            ExtendEnd2D::Start
        } else {
            ExtendEnd2D::End
        };
        let out = extend_to_cutters_2d(
            &c.into(),
            end,
            ExtendMode2D::Smooth,
            &self.chain(cutters, &chart)?,
        )?;
        chart.spatial(out.into())
    }
}
