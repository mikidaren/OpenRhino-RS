//! Atomic picked curve commands, keeping source identity and exact geometry.
use super::super::curve_2d::{corner_join::fillet_corners_2d, Curve2D, ExactCurve2D};
use super::session_pick_chart::PickChart;
use super::session_pick_types::*;
use super::*;
fn bad(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "picked curve edit",
        reason: s.into(),
    }
    .into()
}
fn bounded(n: usize) -> Result<()> {
    if !(1..=256).contains(&n) {
        Err(bad("expected 1 to 256 edit rows"))
    } else {
        Ok(())
    }
}
struct Stage<'a> {
    session: &'a KernelSessionV2,
    records: Vec<RecordDelta>,
    ids: BTreeSet<EntityIdV2>,
}
impl Stage<'_> {
    fn curve(&self, id: &EntityIdV2) -> Result<Curve3D> {
        match self.session.entity(id) {
            Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve.clone()),
            _ => Err(bad("target must be existing exact standalone curve")),
        }
    }
    fn add(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        if self.ids.len() >= 1024 {
            return Err(bad("picked edit output budget exceeded"));
        }
        if !self.ids.insert(id.clone()) {
            return Err(bad("duplicate output identity"));
        }
        let e = self
            .session
            .prepare_entity_batch(std::iter::once(KernelEntityV2::Curve { id, curve }))?;
        self.records.extend(e.records);
        Ok(())
    }
    fn replace(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        if self.ids.len() >= 1024 {
            return Err(bad("picked edit output budget exceeded"));
        }
        if !self.ids.insert(id.clone()) {
            return Err(bad("duplicate target identity"));
        }
        checked_import_curve(&curve)?;
        let before = self
            .session
            .entities
            .get(&id)
            .cloned()
            .ok_or_else(|| bad("missing target"))?;
        let after = Arc::new(KernelEntityV2::Curve {
            id: id.clone(),
            curve,
        });
        if before != after {
            self.records.push(RecordDelta {
                id,
                before: Some(before),
                after: Some(after),
            })
        }
        Ok(())
    }
    fn remove(&mut self, id: EntityIdV2) -> Result<()> {
        if self.ids.len() >= 1024 {
            return Err(bad("picked edit output budget exceeded"));
        }
        self.curve(&id)?;
        if !self.ids.insert(id.clone()) {
            return Err(bad("duplicate consumed identity"));
        }
        let before = self
            .session
            .entities
            .get(&id)
            .cloned()
            .ok_or_else(|| bad("missing target"))?;
        self.records.push(RecordDelta {
            id,
            before: Some(before),
            after: None,
        });
        Ok(())
    }
    fn planar(&self, chart: &PickChart, id: &EntityIdV2) -> Result<ExactCurve2D> {
        chart.planar(&self.curve(id)?)
    }
    fn cutters(
        &self,
        chart: &PickChart,
        target: &EntityIdV2,
        ids: &[EntityIdV2],
    ) -> Result<Vec<ExactCurve2D>> {
        bounded(ids.len())?;
        if ids.contains(target) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(bad("duplicate or self cutter"));
        }
        ids.iter().map(|id| self.planar(chart, id)).collect()
    }
    fn chains(&self, chart: &PickChart, ids: &[EntityIdV2]) -> Result<Vec<Vec<Curve2D>>> {
        bounded(ids.len())?;
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(bad("duplicate curve source"));
        }
        ids.iter().map(|id| chart.chain(&self.curve(id)?)).collect()
    }
    fn pieces(
        &mut self,
        chart: &PickChart,
        pieces: Vec<ExactCurve2D>,
        outputs: Vec<EntityIdV2>,
    ) -> Result<()> {
        bounded(outputs.len())?;
        if pieces.len() != outputs.len() {
            return Err(bad(
                "provide exactly one fresh ID per actual output component",
            ));
        }
        for (c, id) in pieces.into_iter().zip(outputs) {
            self.add(id, chart.spatial(c)?)?;
        }
        Ok(())
    }
}
impl KernelSessionV2 {
    pub(super) fn prepare_pick_curve_edit(
        &self,
        edit: PickCurveEditV2,
    ) -> Result<Option<EntityEdit>> {
        let mut s = Stage {
            session: self,
            records: vec![],
            ids: BTreeSet::new(),
        };
        match edit {
            PickCurveEditV2::Corner {
                first,
                second,
                pick_first,
                pick_second,
                chart,
                corner,
                trim,
                join,
                extend,
                output,
            } => {
                if first == second || join && !trim {
                    return Err(bad("distinct corner sources and Trim required for Join"));
                }
                let chart = PickChart::new(chart)?;
                let a = s.curve(&first)?;
                let b = s.curve(&second)?;
                chart.planar(&a)?;
                chart.planar(&b)?;
                chart.project(pick_first)?;
                chart.project(pick_second)?;
                let (a, b, result) = session_pick_corner::pick_corner(
                    &a,
                    &b,
                    pick_first,
                    pick_second,
                    &corner,
                    extend,
                    join,
                )?;
                if trim {
                    if join {
                        s.remove(first)?;
                        s.remove(second)?;
                    } else {
                        s.replace(first, a)?;
                        s.replace(second, b)?;
                    }
                }
                s.add(output, result)?;
            }
            PickCurveEditV2::Split {
                target,
                cutters,
                chart,
                outputs,
                keep_input,
            } => {
                let chart = PickChart::new(chart)?;
                let t = s.planar(&chart, &target)?;
                let c = s.cutters(&chart, &target, &cutters)?;
                let parts = session_pick_trim::split_pick_curves(&t, &c)?;
                if !keep_input {
                    s.remove(target)?
                }
                s.pieces(&chart, parts, outputs)?;
            }
            PickCurveEditV2::Trim {
                target,
                cutters,
                chart,
                picks,
                keep,
                outputs,
                keep_input,
            } => {
                bounded(picks.len())?;
                let chart = PickChart::new(chart)?;
                let t = s.planar(&chart, &target)?;
                let c = s.cutters(&chart, &target, &cutters)?;
                let p = picks
                    .into_iter()
                    .map(|v| chart.project(v))
                    .collect::<Result<Vec<_>>>()?;
                let parts = session_pick_trim::trim_pick_curves(&t, &c, &p, keep)?;
                if !keep_input {
                    s.remove(target)?
                }
                s.pieces(&chart, parts, outputs)?;
            }
            PickCurveEditV2::Extend {
                target,
                cutters,
                chart,
                end,
                mode,
            } => {
                let chart = PickChart::new(chart)?;
                let t = s.planar(&chart, &target)?;
                let c = s.cutters(&chart, &target, &cutters)?;
                let result = session_pick_trim::extend_pick_curve(&t, &c, end, mode)?;
                s.replace(target, chart.spatial(result)?)?;
            }
            PickCurveEditV2::Offset {
                sources,
                chart,
                closed,
                pick,
                distance,
                corner,
                both_sides,
                cap,
                outputs,
            } => {
                let chart = PickChart::new(chart)?;
                let chain = s
                    .chains(&chart, &sources)?
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>();
                let p = chart.project(pick)?;
                let d = chart.metric_distance(distance)?;
                let parts = session_pick_offset::offset_by_side(
                    &chain, closed, p, d, corner, both_sides, cap,
                )?;
                s.pieces(&chart, parts.into_iter().map(Into::into).collect(), outputs)?;
            }
            PickCurveEditV2::Regions {
                sources,
                chart,
                picks,
                combine,
                outputs,
            } => {
                bounded(picks.len())?;
                bounded(outputs.len())?;
                let chart = PickChart::new(chart)?;
                let rings = s.chains(&chart, &sources)?;
                let p = picks
                    .into_iter()
                    .map(|v| chart.project(v))
                    .collect::<Result<Vec<_>>>()?;
                let regions = session_pick_regions::pick_regions(&rings, &p, combine)?;
                if regions.len() != outputs.len() {
                    return Err(bad("region output count mismatch"));
                }
                for (region, ids) in regions.into_iter().zip(outputs) {
                    if region.holes.len() != ids.holes.len() {
                        return Err(bad("region hole output count mismatch"));
                    }
                    s.add(ids.outer, chart.ring(region.outer)?)?;
                    for (h, id) in region.holes.into_iter().zip(ids.holes) {
                        s.add(id, chart.ring(h)?)?;
                    }
                }
            }
            PickCurveEditV2::FilletCorners {
                sources,
                chart,
                closed,
                radius,
                outputs,
            } => {
                let chart = PickChart::new(chart)?;
                let chain = s
                    .chains(&chart, &sources)?
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>();
                let d = chart.metric_distance(radius)?;
                let parts = fillet_corners_2d(&chain, d, closed)?;
                for id in sources {
                    s.remove(id)?
                }
                s.pieces(&chart, parts.into_iter().map(Into::into).collect(), outputs)?;
            }
            PickCurveEditV2::Close { target } => {
                let c = session_pick_util::close_pick_curve(&s.curve(&target)?)?;
                s.replace(target, c)?;
            }
            PickCurveEditV2::Simplify { target } => {
                let c = session_pick_util::simplify_pick_curve(&s.curve(&target)?)?;
                s.replace(target, c)?;
            }
            PickCurveEditV2::ProjectPlane {
                target,
                origin,
                normal,
                output,
            } => {
                let c = session_pick_util::project_pick_curve(&s.curve(&target)?, origin, normal)?;
                if let Some(output) = output {
                    s.add(output, c)?
                } else {
                    s.replace(target, c)?
                }
            }
            PickCurveEditV2::ProjectFace {
                target,
                body,
                face,
                direction,
                output,
            } => {
                let b = self.body(&EntityIdV2::from(&body))?;
                let c =
                    session_pick_util::project_pick_face(&s.curve(&target)?, b, &face, direction)?;
                if let Some(output) = output {
                    s.add(output, c)?
                } else {
                    s.replace(target, c)?
                }
            }
        }
        if s.records.is_empty() {
            return Ok(None);
        }
        Ok(Some(EntityEdit {
            records: s.records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
        }))
    }
    pub(super) fn divide_picked_curve(
        &self,
        target: &EntityIdV2,
        mode: &PickDivideV2,
    ) -> Result<Vec<Vec3>> {
        let s = Stage {
            session: self,
            records: vec![],
            ids: BTreeSet::new(),
        };
        session_pick_util::divide_pick_curve(&s.curve(target)?, mode)
    }
    pub(super) fn pick_region_areas(
        &self,
        sources: Vec<EntityIdV2>,
        chart: PickChartV2,
        picks: Vec<Vec3>,
        combine: bool,
    ) -> Result<Vec<f64>> {
        bounded(picks.len())?;
        let chart = PickChart::new(chart)?;
        let s = Stage {
            session: self,
            records: vec![],
            ids: BTreeSet::new(),
        };
        let rings = s.chains(&chart, &sources)?;
        let p = picks
            .into_iter()
            .map(|v| chart.project(v))
            .collect::<Result<Vec<_>>>()?;
        let scale = chart.area_scale()?;
        session_pick_regions::pick_regions(&rings, &p, combine)?
            .into_iter()
            .map(|r| {
                let a = super::super::projection::Dyadic::from_f64(r.area)?
                    .mul(super::super::projection::Dyadic::from_f64(scale)?)?
                    .to_f64()?;
                if a.is_finite() && a > 0. {
                    Ok(a)
                } else {
                    Err(bad("invalid world region area"))
                }
            })
            .collect()
    }
}
