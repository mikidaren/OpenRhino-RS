//! Staged atomic planar edits.
use super::*;
#[path = "session_curve_pick.rs"]
mod pick;
#[path = "session_curve_fillet_drag.rs"]
mod fillet_drag;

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
    fn rings(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                if curve.closed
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
                {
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

    fn prepare(&mut self, op: KernelCurveEditV2) -> Result<()> {
        use KernelCurveEditV2::*;
        match op {
            Offset2d {
                curve,
                chart,
                distance,
            } => {
                let chart = Chart::new(chart)?;
                let c = chart.planar(self.source(&curve)?)?;
                self.replace(curve, chart.spatial(c.offset(distance)?)?)
            }
            Trim2d {
                curve,
                chart,
                from,
                to,
            } => {
                let chart = Chart::new(chart)?;
                let c = chart.planar(self.source(&curve)?)?;
                if !from.is_finite() || !to.is_finite() || from >= to {
                    return Err(invalid("trim expects an increasing finite source interval"));
                }
                // Curve2D keeps its range in positively-oriented chart
                // angles, even for a reversed traversal. The command speaks
                // the source frame's authored parameter, not those chart angles.
                let (from, to) = match &c {
                    ExactCurve2D::Primitive(
                        Curve2D::Circle {
                            sense: CurveSense2D::Reversed,
                            ..
                        }
                        | Curve2D::Arc {
                            sense: CurveSense2D::Reversed,
                            ..
                        },
                    ) => Chart::reverse_interval(from, to)?,
                    _ => (from, to),
                };
                self.replace(curve, chart.spatial(c.trim(from, to)?)?)
            }
            Fillet2d {
                incoming,
                outgoing,
                connector,
                chart,
                radius,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, false, |a, b| {
                fillet_curve_2d(a, b, radius)
            }),
            Chamfer2d {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, true, |a, b| {
                chamfer_curve_2d(a, b, first_setback, second_setback)
            }),
            JoinCurves {
                pieces,
                result,
                chart,
                closed,
            } => {
                let chart = Chart::new(chart)?;
                let p = join_exact_curves_2d(&self.chain(&pieces, &chart)?, closed)?;
                let curve = match chart.coalesce_arcs(&p, closed)? {
                    Some(arc) => arc,
                    None => chart.line_chain(p, closed)?,
                };
                self.create(result, curve)
            }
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
            } if engineering => self.fillet_drag(incoming, outgoing, connector, radius, extend, reverse_incoming, reverse_outgoing, chart),
            Fillet2dDirected { incoming, outgoing, connector, chart, radius, extend, reverse_incoming, reverse_outgoing, .. } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, false, |a, b| {
                let mut out = fillet_directed_lines_2d(
                    if reverse_incoming { a.reversed() } else { a },
                    if reverse_outgoing { b.reversed() } else { b }, radius, extend)?;
                // The local solver traversal is temporary: keep source parameter directions.
                if reverse_incoming { out.incoming = out.incoming.reversed(); }
                if reverse_outgoing { out.outgoing = out.outgoing.reversed(); }
                Ok(out)
            }),
            Chamfer2dDirected {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
                extend,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, true, |a, b| {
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
                output_prefix,
            } => self.trim_picked(
                curve,
                cutters,
                Chart::new(chart)?,
                pick,
                additional_picks,
                output_prefix,
            ),
            ExtendPicked {
                curve,
                cutters,
                chart,
                pick,
            } => self.extend_picked(curve, cutters, Chart::new(chart)?, pick),
            OffsetPicked {
                curve,
                chart,
                pick,
                distance,
                both_sides,
                output_prefix,
            } => self.offset_picked(
                curve,
                Chart::new(chart)?,
                pick,
                distance,
                both_sides,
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
            CurveBoolean2d {
                left,
                right,
                results,
                chart,
                mode,
            } => {
                let chart = Chart::new(chart)?;
                let mode = match mode {
                    KernelCurveBooleanOpV2::Union => CurveBoolean2D::Union,
                    KernelCurveBooleanOpV2::Difference => CurveBoolean2D::Difference,
                    KernelCurveBooleanOpV2::Intersection => CurveBoolean2D::Intersection,
                };
                let rows = exact_curve_boolean_2d(
                    &self.rings(&left, &chart)?,
                    &self.rings(&right, &chart)?,
                    mode,
                )?;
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
                        chart.line_chain(p.into_iter().map(Into::into).collect(), true)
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
        // Graph-owned corner edits cannot mix with other edits, whose
        // geometry-only records would bypass ordinary document guards.
        if self.document.is_some() && edits.len() != 1
            && edits.iter().any(|e| matches!(e,
                KernelCurveEditV2::Fillet2dDirected { engineering: true, .. } | KernelCurveEditV2::Chamfer2d { .. } | KernelCurveEditV2::Chamfer2dDirected { .. }))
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
