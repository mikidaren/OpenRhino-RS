//! Staged atomic planar edits.
use super::*;
#[path = "session_curve_pick.rs"]
mod pick;
#[path = "session_curve_fillet_drag.rs"]
mod fillet_drag;
#[path = "session_curve_regions.rs"]
mod curve_regions;

fn native_polyline_ring(curve: &NurbsCurve) -> bool {
    curve.closed
        && curve.degree == 1
        && (4..=LIMIT).contains(&curve.control_points.len())
        && curve.control_points.iter().all(|p| p.weight == 1.)
        && curve.control_points.first() == curve.control_points.last()
        && curve.knots.windows(2).enumerate().all(|(i, k)| {
            if i == 0 || i + 2 == curve.knots.len() {
                k[0] == k[1]
            } else {
                k[0] < k[1]
            }
        })
}

enum BooleanOutputChart {
    Exact(Chart),
    Rectangle(RectangleBooleanChart),
}

#[derive(Clone, Copy)]
enum ControlSeam {
    Open,
    Clamped { last: usize },
    Periodic { degree: usize, shift: usize },
}
impl ControlSeam {
    fn of(curve: &NurbsCurve) -> Result<Self> {
        if !curve.closed { return Ok(Self::Open); }
        let n = curve.control_points.len();
        let p = curve.degree;
        let (a, b) = curve.domain();
        if curve.knots[..=p].iter().all(|&k| k == a) && curve.knots[n..].iter().all(|&k| k == b) {
            return Ok(Self::Clamped { last: n - 1 });
        }
        let shift = n - p;
        if shift <= p || curve.control_points[..p] != curve.control_points[shift..] {
            return Err(invalid("closed curve has no identifiable control seam"));
        }
        Ok(Self::Periodic { degree: p, shift })
    }
    fn pair(self, index: usize) -> (usize, Option<usize>) {
        match self {
            Self::Clamped { last } if index == 0 || index == last => (0, Some(last)),
            Self::Periodic { degree, shift } if index < degree => (index, Some(index + shift)),
            Self::Periodic { shift, .. } if index >= shift => (index - shift, Some(index)),
            _ => (index, None),
        }
    }
}

struct Staged<'a> {
    session: &'a KernelSessionV2,
    claimed: BTreeSet<EntityIdV2>,
    records: Vec<RecordDelta>,
    graph: Option<DocumentGraphV2>,
    next_uuid: u64,
}

impl Staged<'_> {
    fn source(&self, id: &EntityIdV2) -> Result<&Curve3D> {
        match self.session.entity(id) {
            Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve),
            Some(_) => Err(invalid("source entity is not a standalone curve")),
            None => Err(KernelSessionErrorV2::MissingEntity(id.clone())),
        }
    }
    fn claim(&mut self, id: &EntityIdV2) -> Result<()> {
        if self.claimed.len() >= MAX_IMPORT_BATCH_BODIES {
            return Err(invalid("batch write budget exceeded"));
        }
        if !self.claimed.insert(id.clone()) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id.clone()));
        }
        Ok(())
    }
    fn replace(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        self.claim(&id)?;
        checked_import_curve(&curve)?;
        if self.source(&id)? == &curve {
            return Ok(());
        }
        let before = self.session.entities.get(&id).cloned();
        let after = Some(Arc::new(KernelEntityV2::Curve {
            id: id.clone(),
            curve,
        }));
        self.records.push(RecordDelta { id, before, after });
        Ok(())
    }
    fn create(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        self.claim(&id)?;
        checked_import_curve(&curve)?;
        if let Some(edit) = self.session.insert(KernelEntityV2::Curve { id, curve })? {
            self.records.extend(edit.records);
        }
        Ok(())
    }
    fn chain(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if !(1..=LIMIT).contains(&ids.len()) {
            return Err(invalid("expected a bounded nonempty curve list"));
        }
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(invalid("duplicate source in curve list"));
        }
        ids.iter()
            .map(|id| chart.planar(self.source(id)?))
            .collect()
    }
    // Only directed JoinCurves can use the larger linear path. All other
    // callers retain the original bounded general-purpose planar chain.
    fn join_chain(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if ids.len() <= LIMIT { return self.chain(ids, chart); }
        if ids.len() > MAX_JOIN_LINE_PIECES {
            return Err(invalid("JoinCurves exceeds native curve control capacity"));
        }
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(invalid("duplicate source in curve list"));
        }
        ids.iter().map(|id| {
            let curve = self.source(id)?;
            if !matches!(curve, Curve3D::Line { .. }) {
                return Err(unsupported("large JoinCurves requires genuine straight line sources; join smaller curved groups separately"));
            }
            chart.planar(curve)
        }).collect()
    }

    fn rings(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                if native_polyline_ring(curve) {
                    let uv = curve
                        .control_points
                        .iter()
                        .map(|p| chart.project(p.pos))
                        .collect::<Result<Vec<_>>>()?;
                    return Ok(uv
                        .windows(2)
                        .map(|v| {
                            Curve2D::Line {
                                start: v[0],
                                end: v[1],
                            }
                            .into()
                        })
                        .collect());
                }
            }
        }
        self.chain(ids, chart)
    }
    fn native_rectangle_vertices(&self, ids: &[EntityIdV2]) -> Result<Option<[Vec3; 4]>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                if native_polyline_ring(curve) && curve.control_points.len() == 5 {
                    let p = &curve.control_points;
                    return Ok(Some([p[0].pos, p[1].pos, p[2].pos, p[3].pos]));
                }
            }
        }
        let [a, b, c, d] = ids else {
            return Ok(None);
        };
        let mut starts = [Vec3::zero(); 4];
        let mut ends = [Vec3::zero(); 4];
        for (i, id) in [a, b, c, d].into_iter().enumerate() {
            let Curve3D::Line { start, end } = self.source(id)? else {
                return Ok(None);
            };
            starts[i] = *start;
            ends[i] = *end;
        }
        Ok((0..4)
            .all(|i| ends[i] == starts[(i + 1) % 4])
            .then_some(starts))
    }

    fn corner_lines(
        &self,
        ids: &[EntityIdV2],
        chart: &Chart,
        closed: bool,
    ) -> Result<Vec<Curve2D>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                // A clamped degree-one polyline only, never a sampled curve.
                if curve.closed != closed
                    || curve.degree != 1
                    || !(3..=LIMIT).contains(&curve.control_points.len())
                    || curve.control_points.iter().any(|p| p.weight != 1.)
                    || (curve.control_points.first() == curve.control_points.last()) != closed
                    || curve.knots.len() != curve.control_points.len() + 2
                    || !curve.knots.windows(2).enumerate().all(|(i, k)| {
                        if i == 0 || i + 2 == curve.knots.len() {
                            k[0] == k[1]
                        } else {
                            k[0] < k[1]
                        }
                    })
                {
                    return Err(unsupported(
                        "fillet corners needs a clamped native line polyline",
                    ));
                }
                let uv = curve
                    .control_points
                    .iter()
                    .map(|p| chart.project(p.pos))
                    .collect::<Result<Vec<_>>>()?;
                return Ok(uv
                    .windows(2)
                    .map(|v| Curve2D::Line {
                        start: v[0],
                        end: v[1],
                    })
                    .collect());
            }
        }
        self.chain(ids, chart)?
            .into_iter()
            .map(|c| match c {
                ExactCurve2D::Primitive(p @ Curve2D::Line { .. }) => Ok(p),
                _ => Err(unsupported("fillet corners needs directed native lines")),
            })
            .collect()
    }

    fn offset_primitives(
        &self,
        ids: &[EntityIdV2],
        chart: &Chart,
        closed: bool,
    ) -> Result<Vec<Curve2D>> {
        if let [id] = ids {
            if matches!(self.source(id)?, Curve3D::NurbsCurve { .. }) {
                return self.corner_lines(ids, chart, closed);
            }
        }
        self.chain(ids, chart)?
            .into_iter()
            .map(|p| match p {
                ExactCurve2D::Primitive(v) => Ok(v),
                _ => Err(unsupported("requires exact primitive curves")),
            })
            .collect()
    }
    fn components(
        &mut self,
        ids: Vec<EntityIdV2>,
        curves: Vec<Curve2D>,
        chart: &Chart,
    ) -> Result<()> {
        if ids.len() != curves.len() || ids.len() > LIMIT {
            return Err(invalid(
                "one explicit fresh ID per exact output component required",
            ));
        }
        for (id, c) in ids.into_iter().zip(curves) {
            self.create(id, chart.spatial(c.into())?)?;
        }
        Ok(())
    }
    fn regions(
        &mut self,
        rows: Vec<crate::brep::v2::curve_2d::CurveRegion2D>,
        ids: Vec<KernelCurveRegionIdsV2>,
        chart: &Chart,
    ) -> Result<()> {
        if rows.len() != ids.len() || ids.len() > LIMIT {
            return Err(invalid("result region ID count mismatch"));
        }
        for (row, id) in rows.into_iter().zip(ids) {
            if row.holes.len() != id.holes.len() {
                return Err(invalid("result hole ID count mismatch"));
            }
            region_area_2d(&row)?;
            let ring =
                |p: Vec<Curve2D>| chart.line_chain(p.into_iter().map(Into::into).collect(), true);
            self.create(id.outer, ring(row.outer)?)?;
            for (h, i) in row.holes.into_iter().zip(id.holes) {
                self.create(i, ring(h)?)?;
            }
        }
        Ok(())
    }
    fn corner(
        &mut self,
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        chart: Chart,
        chamfer: bool,
        join: bool,
        edit: impl FnOnce(
            Curve2D,
            Curve2D,
        )
            -> std::result::Result<crate::brep::v2::curve_2d::CornerEdit2D, BrepV2Error>,
    ) -> Result<()> {
        let (ExactCurve2D::Primitive(a), ExactCurve2D::Primitive(b)) = (
            chart.planar(self.source(&incoming)?)?,
            chart.planar(self.source(&outgoing)?)?,
        ) else {
            return Err(unsupported(
                "corner has uncertified support; expected directed primitive lines",
            ));
        };
        let out = edit(a, b)?;
        if join {
            let first=chart.spatial(out.incoming.into())?;
            let middle=chart.spatial(out.connector.into())?;
            let last=chart.spatial(out.outgoing.into())?;
            return self.publish_joined_corner([incoming,outgoing],connector,&first,&middle,&last);
        }
        // An oblique chamfer creates a third entity. The legacy geometry-only
        // edit cannot assign that connector a document object and layer.
        if self.session.document_graph().is_some()
            && matches!(out.connector, Curve2D::Line { .. })
            && crate::brep::v2::curve_2d::has_oblique_support(a, b)
        {
            return Err(unsupported("oblique chamfer requires a graph-owned connector in an authored document"));
        }
        let owner = if chamfer && self.session.document_graph().is_some() {
            Some(self.chamfer_connector_owner(&incoming, &outgoing)?)
        } else {
            None
        };
        self.replace(incoming, chart.spatial(out.incoming.into())?)?;
        self.replace(outgoing, chart.spatial(out.outgoing.into())?)?;
        self.create(connector.clone(), chart.spatial(out.connector.into())?)?;
        if let Some(owner) = owner {
            self.add_linked_pick(&owner, connector, false)?;
        }
        Ok(())
    }

    fn publish_joined_corner(
        &mut self, [a,b]:[EntityIdV2;2], result:EntityIdV2,
        first:&Curve3D, middle:&Curve3D, last:&Curve3D,
    ) -> Result<()> {
        let curve=super::super::session_exact_replace::rational::join_corner_parts(first,middle,last)?;
        let (row_a,row_b)=(self.pick_row(&a)?,self.pick_row(&b)?);
        let owner=row_a.or(row_b).cloned();
        self.retire_region_source(&a)?;
        self.retire_region_source(&b)?;
        self.create(result.clone(),curve)?;
        if let Some(owner)=owner {self.add_linked_pick(&owner,result,true)?;}
        Ok(())
    }

    fn chamfer_picked(&mut self, incoming: EntityIdV2, outgoing: EntityIdV2, connector: EntityIdV2,
                      picks: [Vec3; 2], setbacks: [f64; 2], extend: bool, connector_only: bool, join: bool) -> Result<()> {
        if incoming == outgoing || setbacks.iter().any(|d| !d.is_finite() || *d <= 0.) {
            return Err(invalid("choose two distinct lines and positive chamfer distances"));
        }
        let arc_edit = match (self.source(&incoming)?, self.source(&outgoing)?) {
            (Curve3D::Line { start, end }, arc @ Curve3D::Arc { .. }) =>
                Some(super::replacement::chamfer_line_arc(*start, *end, arc, picks, setbacks)?),
            (arc @ Curve3D::Arc { .. }, Curve3D::Line { start, end }) => {
                let (line, arc, p, q) = super::replacement::chamfer_line_arc(
                    *start, *end, arc, [picks[1], picks[0]], [setbacks[1], setbacks[0]])?;
                Some((arc, line, q, p))
            }
            _ => None,
        };
        if let Some((a,b,start,end)) = arc_edit {
            return self.publish_picked_chamfer([incoming,outgoing],connector,a,b,
                Curve3D::Line {start,end},connector_only,join);
        }
        let ends = |id| match self.source(id)? {
            Curve3D::Line { start, end } => Ok((*start, *end)),
            _ => Err(invalid("choose two straight lines for this chamfer")),
        };
        let (a0, a1) = ends(&incoming)?;
        let (b0, b1) = ends(&outgoing)?;
        let u = (a1 - a0) * (1. / distance(a0, a1)?);
        let v = (b1 - b0) * (1. / distance(b0, b1)?);
        let cross = u.cross(v);
        let sin = distance(Vec3::zero(), cross)?;
        if sin == 0. { return Err(invalid("parallel lines have no chamfer corner")); }
        let n = cross * (1. / sin);
        let delta = b0 - a0;
        let sa = delta.cross(v).dot(n) / sin;
        let sb = delta.cross(u).dot(n) / sin;
        let ca = a0 + u * sa;
        let cb = b0 + v * sb;
        if distance(ca, cb)? > GEOMETRY_TOLERANCE {
            return Err(invalid("line supports do not meet; choose two coplanar lines"));
        }
        let trim = |start: Vec3, end: Vec3, dir: Vec3, offset: f64, corner: Vec3, pick: Vec3, setback: f64| {
            let side = (pick - corner).dot(dir);
            if !side.is_finite() || side.abs() <= GEOMETRY_TOLERANCE {
                return Err(invalid("pick a retained side away from the support intersection"));
            }
            if !extend && (offset < -GEOMETRY_TOLERANCE || offset > distance(start, end)? + GEOMETRY_TOLERANCE) {
                return Err(invalid("the corner lies beyond an endpoint; enable line extension"));
            }
            let at = corner + dir * setback.copysign(side);
            let (start, end) = if side < 0. { (start, at) } else { (at, end) };
            if !((end - start).dot(dir) > 0.) {
                return Err(invalid("chamfer distance consumes the retained end; enter a smaller distance"));
            }
            if (distance(corner, at)? - setback).abs() > GEOMETRY_TOLERANCE ||
               distance(Vec3::zero(), (at - corner).cross(dir))? > GEOMETRY_TOLERANCE {
                return Err(invalid("chamfer distance cannot be represented at model precision"));
            }
            Ok((Curve3D::Line { start, end }, at))
        };
        let (a, start) = trim(a0, a1, u, sa, ca, picks[0], setbacks[0])?;
        let (b, end) = trim(b0, b1, v, sb, cb, picks[1], setbacks[1])?;
        self.publish_picked_chamfer([incoming,outgoing],connector,a,b,
            Curve3D::Line {start,end},connector_only,join)
    }

    fn publish_picked_chamfer(&mut self, [incoming,outgoing]: [EntityIdV2;2], connector: EntityIdV2,
        a: Curve3D, b: Curve3D, bridge: Curve3D, connector_only: bool, join: bool) -> Result<()> {
        if join {return self.publish_joined_corner([incoming,outgoing],connector,&a,&bridge,&b);}
        let owner = if self.session.document_graph().is_some() {
            Some(self.chamfer_connector_owner(&incoming, &outgoing)?)
        } else { None };
        if !connector_only {
            self.replace(incoming, a)?;
            self.replace(outgoing, b)?;
        }
        self.create(connector.clone(), bridge)?;
        if let Some(owner) = owner { self.add_linked_pick(&owner, connector, false)?; }
        Ok(())
    }

    fn rebuild_curves(&mut self, sources: Vec<EntityIdV2>, count: usize, degree: usize) -> Result<()> {
        if sources.is_empty() || !(1..=crate::ops::REBUILD_MAX_DEGREE).contains(&degree) || count <= degree ||
            count.saturating_mul(count).saturating_mul(sources.len()) > session_batch_types::MAX_BATCH_WORK {
            return Err(invalid(&format!("Rebuild needs Count greater than Degree (1–{}) and a bounded solve",
                crate::ops::REBUILD_MAX_DEGREE)));
        }
        self.session.check_exact_edit_access(&sources)?;
        for id in sources {
            let original = match self.source(&id)? {
                Curve3D::Line { start, end } => NurbsCurve::line(*start, *end),
                Curve3D::Arc { frame, radius, angles } => NurbsCurve::arc_on_plane(*frame, *radius,
                    angles.min.to_degrees(), angles.max.to_degrees()).map_err(BrepV2Error::from)?,
                Curve3D::Circle { frame, radius } => NurbsCurve::circle_on_plane(*frame, *radius).map_err(BrepV2Error::from)?,
                Curve3D::Ellipse { frame, radius_x, radius_y } => {
                    let mut unit = NurbsCurve::circle_on_plane(Plane::xy(), 1.).map_err(BrepV2Error::from)?;
                    for cp in &mut unit.control_points {
                        cp.pos = frame.point_at(cp.pos.x * *radius_x, cp.pos.y * *radius_y);
                    }
                    unit
                }
                Curve3D::NurbsCurve { curve } => curve.clone(),
            };
            let closed = original.closed;
            // An endpoint-clamped rebuild honors the requested stored pole count.
            // On a closed source the duplicate seam is included in Count; no extra
            // periodic controls are silently added, and this fit does not promise G1 at the seam.
            let mut source = original;
            source.closed = false;
            let mut rebuilt = crate::ops::rebuild_curve_clamped(&source, degree, count).map_err(BrepV2Error::from)?;
            if closed {
                let seam = rebuilt.control_points[0];
                let end = rebuilt.control_points.last_mut().ok_or_else(|| invalid("empty rebuilt curve"))?;
                if distance(seam.pos, end.pos)? > GEOMETRY_TOLERANCE {
                    return Err(invalid("rebuilt curve cannot close at the source seam"));
                }
                *end = seam;
                rebuilt.closed = true;
            }
            self.replace(id, Curve3D::NurbsCurve { curve: rebuilt })?;
        }
        Ok(())
    }

    fn edit_curve_controls(&mut self, id: EntityIdV2, indices: &[usize], map: impl Fn(Vec3) -> Vec3) -> Result<()> {
        self.session.check_exact_edit_access(std::slice::from_ref(&id))?;
        let Curve3D::NurbsCurve { curve: source } = self.source(&id)? else {
            return Err(invalid("control edit requires a standalone NURBS curve"));
        };
        if indices.is_empty() { return Err(invalid("select one or more curve controls")); }
        if indices.iter().any(|&i| i >= source.control_points.len()) {
            return Err(invalid("curve control index is out of range"));
        }
        let seam = ControlSeam::of(source)?;
        let mut curve = source.clone();
        for &index in indices {
            let (primary, alias) = seam.pair(index);
            // Every pole is calculated from the original curve, including
            // two selections that refer to the same stored seam position.
            let point = map(source.control_points[primary].pos);
            curve.control_points[primary].pos = point;
            if let Some(alias) = alias { curve.control_points[alias].pos = point; }
        }
        self.replace(id, Curve3D::NurbsCurve { curve })
    }

    fn prepare(&mut self, op: KernelCurveEditV2) -> Result<()> {
        use KernelCurveEditV2::*;
        match op {
            MoveCurveControl { curve, index, point } => self.edit_curve_controls(curve, &[index], |_| point),
            SetCurveControlCoordinates { curve, indices, axes, world_point, frame } => {
                let project = super::super::session_batch_curve::SetPtProjection::new(
                    axes, world_point, frame.unwrap_or_else(Plane::xy),
                )?;
                self.edit_curve_controls(curve, &indices, |point| project.point(point))
            }
            RebuildCurves { sources, count, degree } => self.rebuild_curves(sources, count, degree),
            Offset2d {
                curve,
                chart,
                distance,
            } => {
                let source = self.source(&curve)?;
                let edited = match *source {
                    Curve3D::Line { start, end } => {
                        let chart = UnaryChart::for_line(chart, start, end)?;
                        if distance == 0. {
                            source.clone()
                        } else {
                            let line = chart.line(start, end)?;
                            chart.spatial_line(crate::brep::v2::curve_2d::offset_curve_2d(line, distance)?)?
                        }
                    }
                    Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
                        let sense = conic_sense(chart, &frame)?;
                        let next = radius - sense * distance;
                        if distance != 0. && next == radius {
                            return Err(unsupported("offset radius change is not representable"));
                        }
                        conic_with_radius(source, next)?
                    }
                    _ => {
                        let chart = Chart::new(chart)?;
                        chart.spatial(chart.planar(source)?.offset(distance)?)?
                    }
                };
                self.replace(curve, edited)
            }
            Trim2d { curve, chart, from, to } => {
                if !from.is_finite() || !to.is_finite() || from >= to {
                    return Err(invalid("trim expects an increasing finite source interval"));
                }
                let source = self.source(&curve)?;
                let edited = match *source {
                    Curve3D::Line { start, end } => {
                        let chart = UnaryChart::for_line(chart, start, end)?;
                        let line = chart.line(start, end)?;
                        let Curve3D::Line { start: a, end: b } = chart.spatial_line(
                            crate::brep::v2::curve_2d::trim_curve_2d(line, from, to)?
                        )? else { unreachable!("unary line solver") };
                        Curve3D::Line {
                            start: if from == 0. { start } else { a },
                            end: if to == 1. { end } else { b },
                        }
                    }
                    Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
                        conic_sense(chart, &frame)?;
                        let (lo, hi) = match *source {
                            Curve3D::Arc { angles, .. } => (angles.min, angles.max),
                            _ => (0., TAU),
                        };
                        if from < lo || to > hi {
                            return Err(invalid("trim interval is outside the source support"));
                        }
                        if matches!(source, Curve3D::Circle { .. }) && from == lo && to == hi {
                            source.clone()
                        } else {
                            Curve3D::Arc { frame, radius, angles: ParameterRange { min: from, max: to } }
                        }
                    }
                    _ => {
                        let chart = Chart::new(chart)?;
                        chart.spatial(chart.planar(source)?.trim(from, to)?)?
                    }
                };
                self.replace(curve, edited)
            }
            Fillet2d {
                incoming,
                outgoing,
                connector,
                chart,
                radius,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, false, false, |a, b| {
                fillet_curve_2d(a, b, radius)
            }),
            Chamfer2d {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, true, false, |a, b| {
                chamfer_curve_2d(a, b, first_setback, second_setback)
            }),
            JoinCurves {
                pieces,
                result,
                chart,
                closed,
            } => {
                let chart = Chart::new(chart)?;
                let p = join_exact_curves_2d(&self.join_chain(&pieces, &chart)?, closed)?;
                let curve = match chart.coalesce_arcs(&p, closed)? {
                    Some(arc) => arc,
                    None => chart.line_chain(p, closed)?,
                };
                self.create(result, curve)
            }
            Fillet2dDirected { connector_only: true, join: true, .. }
            | Chamfer2dDirected { connector_only: true, join: true, .. } =>
                Err(invalid("Join requires trimming the input curves")),
            Fillet2dDirected {
                incoming, outgoing, connector, radius, retained_picks: Some(picks), connector_only, join, ..
            } => self.fillet_arcs_picked(incoming, outgoing, connector, radius, picks, connector_only, join),
            Fillet2dDirected {
                incoming,
                outgoing,
                connector,
                chart,
                radius,
                extend,
                reverse_incoming,
                reverse_outgoing,
                engineering,
                retained_picks: None,
                connector_only,
                join,
            } if engineering => self.fillet_drag(incoming, outgoing, connector, radius, extend, reverse_incoming, reverse_outgoing, chart, connector_only, join),
            Fillet2dDirected { connector_only: true, .. } =>
                Err(invalid("connector-only fillet needs an engineering line or retained-side conic pick")),
            Fillet2dDirected { incoming, outgoing, connector, chart, radius, extend, reverse_incoming, reverse_outgoing, join, .. } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, false, join, |a, b| {
                let mut out = fillet_directed_lines_2d(
                    if reverse_incoming { a.reversed() } else { a },
                    if reverse_outgoing { b.reversed() } else { b }, radius, extend)?;
                // The local solver traversal is temporary: keep source parameter directions.
                if reverse_incoming { out.incoming = out.incoming.reversed(); }
                if reverse_outgoing { out.outgoing = out.outgoing.reversed(); }
                Ok(out)
            }),
            Chamfer2dDirected { incoming, outgoing, connector, first_setback, second_setback,
                extend, retained_picks: Some(picks), connector_only, join, .. } =>
                self.chamfer_picked(incoming, outgoing, connector, picks, [first_setback, second_setback], extend, connector_only, join),
            Chamfer2dDirected { connector_only: true, .. } =>
                Err(invalid("connector-only chamfer needs retained-side picks")),
            Chamfer2dDirected {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
                extend,
                retained_picks: None,
                connector_only: false,
                join,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, true, join, |a, b| {
                chamfer_directed_lines_2d(a, b, first_setback, second_setback, extend)
            }),
            JoinCurvesOriented {
                pieces,
                result,
                chart,
                closed,
                allow_reverse,
                tolerance,
            } => {
                let chart = Chart::new(chart)?;
                let p = join_ordered_exact_2d(
                    &self.chain(&pieces, &chart)?,
                    closed,
                    allow_reverse,
                    tolerance,
                )?;
                let curve = match chart.coalesce_arcs(&p, closed)? {
                    Some(arc) => arc,
                    None => chart.line_chain(p, closed)?,
                };
                self.create(result, curve)
            }
            FilletCorners2d {
                pieces,
                results,
                chart,
                closed,
                radius,
            } => {
                let chart = Chart::new(chart)?;
                let lines = self.corner_lines(&pieces, &chart, closed)?;
                let rounded = fillet_corners_2d(&lines, radius, closed)?;
                if results.len() != rounded.len() {
                    return Err(invalid(
                        "fillet corners requires one explicit new ID per component",
                    ));
                }
                for (id, component) in results.into_iter().zip(rounded) {
                    self.create(id, chart.spatial(component.into())?)?;
                }
                Ok(())
            }
            OffsetChain2d {
                pieces,
                results,
                chart,
                closed,
                distance,
                corner,
                both_sides,
            } => {
                let chart = Chart::new(chart)?;
                let source = self.offset_primitives(&pieces, &chart, closed)?;
                let output = if both_sides {
                    offset_both_sides_2d(&source, closed, distance, corner.into())?
                        .into_iter()
                        .flatten()
                        .collect()
                } else {
                    offset_chain_2d(&source, closed, distance, corner.into())?
                };
                self.components(results, output, &chart)
            }
            OffsetThroughPoint2d {
                pieces,
                results,
                chart,
                closed,
                point,
                corner,
            } => {
                let chart = Chart::new(chart)?;
                let source = self.offset_primitives(&pieces, &chart, closed)?;
                let output = offset_chain_through_point_2d(&source, closed, point, corner.into())?;
                self.components(results, output, &chart)
            }
            SplitByCutters2d {
                curve,
                cutters,
                results,
                chart,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = split_by_cutters_2d(&source, &self.chain(&cutters, &chart)?)?;
                self.components(
                    results,
                    output.into_iter().flat_map(|p| p.curves).collect(),
                    &chart,
                )
            }
            TrimByCutters2d {
                curve,
                cutters,
                results,
                chart,
                remove_at_chart_parameter,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = trim_by_cutters_2d(
                    &source,
                    &self.chain(&cutters, &chart)?,
                    remove_at_chart_parameter,
                )?;
                self.components(
                    results,
                    output.into_iter().flat_map(|p| p.curves).collect(),
                    &chart,
                )
            }
            Extend2d {
                curve,
                cutters,
                chart,
                end,
                mode,
                distance,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = match (distance, cutters.is_empty()) {
                    (Some(d), true) => extend_2d(&source, end.into(), mode.into(), d)?,
                    (None, false) => extend_to_cutters_2d(
                        &source,
                        end.into(),
                        mode.into(),
                        &self.chain(&cutters, &chart)?,
                    )?,
                    _ => {
                        return Err(invalid(
                            "specify either distance or cutters, not both or neither",
                        ))
                    }
                };
                self.replace(curve, chart.spatial(output.into())?)
            }
            TrimPicked {
                curve,
                cutters,
                chart,
                pick,
                additional_picks,
                world_picks,
                output_prefix,
            } => {
                let picks = std::iter::once(pick).chain(additional_picks).collect();
                self.trim_picked(curve, cutters, chart, picks, world_picks, output_prefix)
            },
            ExtendPicked {
                curve,
                cutters,
                chart,
                pick,
                world_pick,
            } => self.extend_picked(curve, cutters, chart, pick, world_pick),
            OffsetPicked {
                curve,
                chart,
                pick,
                distance,
                both_sides,
                corner,
                cap,
                output_prefix,
            } => self.offset_picked(
                curve,
                chart,
                pick,
                distance,
                both_sides,
                corner.into(),
                cap,
                output_prefix,
            ),
            RoomRegions2d {
                rings,
                results,
                chart,
            } => {
                let chart = Chart::new(chart)?;
                if rings.is_empty()
                    || rings.len() > LIMIT
                    || rings.iter().collect::<BTreeSet<_>>().len() != rings.len()
                {
                    return Err(invalid("expected unique bounded ring IDs"));
                }
                let input = rings
                    .iter()
                    .map(|id| {
                        self.rings(std::slice::from_ref(id), &chart)?
                            .into_iter()
                            .map(|c| match c {
                                ExactCurve2D::Primitive(v) => Ok(v),
                                _ => Err(unsupported("uncertified room ring support")),
                            })
                            .collect::<Result<Vec<_>>>()
                    })
                    .collect::<Result<Vec<_>>>()?;
                self.regions(room_regions_2d(&input)?, results, &chart)
            }
            CurveBooleanRegions { sources, picks, chart, combine, output_prefix, layer, delete_input } =>
                self.curve_boolean_regions(sources, picks, chart, combine, output_prefix, layer, delete_input),
            CurveBoolean2d {
                left,
                right,
                results,
                chart,
                mode,
            } => {
                let mode = match mode {
                    KernelCurveBooleanOpV2::Union => CurveBoolean2D::Union,
                    KernelCurveBooleanOpV2::Difference => CurveBoolean2D::Difference,
                    KernelCurveBooleanOpV2::Intersection => CurveBoolean2D::Intersection,
                };
                let exact: Result<_> = (|| {
                    let chart = Chart::new(chart)?;
                    let rows = exact_curve_boolean_2d(
                        &self.rings(&left, &chart)?,
                        &self.rings(&right, &chart)?,
                        mode,
                    )?;
                    Ok((rows, chart))
                })();
                let (rows, output_chart) = match exact {
                    Ok((rows, chart)) => (rows, BooleanOutputChart::Exact(chart)),
                    Err(failure @ KernelSessionErrorV2::Geometry(
                        BrepV2Error::UnsupportedGeometry { .. },
                    )) => {
                        let (Some(left), Some(right)) = (
                            self.native_rectangle_vertices(&left)?,
                            self.native_rectangle_vertices(&right)?,
                        ) else {
                            return Err(failure);
                        };
                        let plane = RectangleBooleanChart::new(chart, left)?;
                        let (left, bounds) = plane.rectangle(left, None)?;
                        let (right, _) = plane.rectangle(right, Some(bounds))?;
                        let rows = exact_curve_boolean_2d(&left, &right, mode)?;
                        (rows, BooleanOutputChart::Rectangle(plane))
                    }
                    Err(failure) => return Err(failure),
                };
                if results.len() != rows.len() {
                    return Err(invalid(
                        "result region ID count does not match exact Boolean output",
                    ));
                }
                for (row, ids) in rows.into_iter().zip(results) {
                    if ids.holes.len() != row.holes.len() {
                        return Err(invalid("hole ID count does not match exact Boolean output"));
                    }
                    let ring = |p: Vec<Curve2D>| {
                        let p = p.into_iter().map(Into::into).collect();
                        match &output_chart {
                            BooleanOutputChart::Exact(chart) => chart.line_chain(p, true),
                            BooleanOutputChart::Rectangle(chart) => {
                                lifted_line_chain(p, true, |p| chart.lift(p))
                            }
                        }
                    };
                    self.create(ids.outer, ring(row.outer)?)?;
                    for (hole, id) in row.holes.into_iter().zip(ids.holes) {
                        self.create(id, ring(hole)?)?;
                    }
                }
                Ok(())
            }
        }
    }
}

impl KernelSessionV2 {
    /// Read-only room certificate query against the immutable current revision.
    /// Each input ID must identify a distinct standalone closed ring.
    pub fn room_area_certificates(
        &self,
        rings: &[EntityIdV2],
        plane: KernelLocalPlaneV2,
    ) -> Result<Vec<crate::brep::v2::curve_2d::regions::AreaCertificate2D>> {
        if rings.is_empty()
            || rings.len() > LIMIT
            || rings.iter().collect::<BTreeSet<_>>().len() != rings.len()
        {
            return Err(invalid("expected unique bounded ring IDs"));
        }
        let chart = Chart::new(plane)?;
        let reader = Staged {
            session: self,
            claimed: BTreeSet::new(),
            records: Vec::new(),
            graph: None,
            next_uuid: 1,
        };
        let inputs = rings
            .iter()
            .map(|id| {
                reader
                    .rings(std::slice::from_ref(id), &chart)?
                    .into_iter()
                    .map(|c| match c {
                        ExactCurve2D::Primitive(v) => Ok(v),
                        _ => Err(unsupported("uncertified room ring support")),
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        room_regions_2d(&inputs)?
            .iter()
            .map(|r| region_area_2d(r).map_err(Into::into))
            .collect()
    }

    pub(in crate::brep::v2::session) fn prepare_curve_edits(
        &self,
        edits: Vec<KernelCurveEditV2>,
    ) -> Result<Option<EntityEdit>> {
        if !(1..=LIMIT).contains(&edits.len()) {
            return Err(invalid("expected 1 to 256 edits"));
        }
        if edits.iter().fold(0usize, |work, edit| work.saturating_add(join_control_work(edit))) > session_batch_types::MAX_BATCH_WORK {
            return Err(invalid("JoinCurves batch control budget exceeded"));
        }
        // Graph-owned corner edits cannot mix with other edits, whose
        // geometry-only records would bypass ordinary document guards.
        if self.document.is_some() && edits.len() != 1
            && edits.iter().any(|e| matches!(e,
                KernelCurveEditV2::CurveBooleanRegions { .. } | KernelCurveEditV2::Fillet2dDirected { join: true, .. } | KernelCurveEditV2::Fillet2dDirected { engineering: true, .. } | KernelCurveEditV2::Fillet2dDirected { retained_picks: Some(_), .. } | KernelCurveEditV2::Chamfer2d { .. } | KernelCurveEditV2::Chamfer2dDirected { .. }))
        {
            return Err(unsupported("authored corner requires a single atomic edit"));
        }
        let mut stage = Staged {
            session: self,
            claimed: BTreeSet::new(),
            records: Vec::new(),
            graph: None,
            next_uuid: 1,
        };
        for edit in edits {
            stage.prepare(edit)?;
        }
        if stage.graph.is_some() {
            return stage.finish_pick_graph();
        }
        Ok((!stage.records.is_empty()).then_some(EntityEdit {
            records: stage.records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}
