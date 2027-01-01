//! Ordered, target-preserving cutter reads and one atomic replacement journal.
//! Neither geometry IDs nor document bindings are published during preparation.
use super::session_document::{
    DocumentGeometryV2, DocumentIdV2, DocumentObjectModeV2, DocumentOwnerV2,
};
use super::*;
use crate::brep::v2::command::KernelLocalPlaneV2;
use serde::{Deserialize, Serialize};
#[path = "session_exact_linear_join.rs"]
mod linear;
#[path = "session_exact_rational_join.rs"]
pub(super) mod rational;
#[path = "session_exact_split_points.rs"]
mod points;
pub(super) use points::{clamp_spline_ends, forward_spline_contacts};
#[path = "session_exact_join_sheets.rs"]
mod sheets;
#[path = "session_wire_cut.rs"]
mod wire_cut;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    tag = "operation",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ExactReplacementV2 {
    FilletCorners {
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        sources: Vec<EntityIdV2>,
        output_prefix: String,
        #[serde(deserialize_with = "session_curve_edit::replacement::chart_wire")]
        chart: KernelLocalPlaneV2,
        radius: f64,
    },
    CloseCurve {
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        sources: Vec<EntityIdV2>,
        output_prefix: String,
    },
    ExplodeObjects {
        #[serde(deserialize_with = "read_explode_sources")]
        sources: Vec<EntityIdV2>,
        output_prefix: String,
    },
    ExplodeCurves {
        #[serde(deserialize_with = "read_explode_sources")]
        sources: Vec<EntityIdV2>,
        output_prefix: String,
    },
    WireCut {
        wire: EntityIdV2,
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        targets: Vec<EntityIdV2>,
        #[serde(deserialize_with = "super::super::migrate::strict_stream_v2::point")]
        direction: Vec3,
        depth: f64,
        both_sides: bool,
        keep_all: bool,
        output_prefix: String,
    },
    Join {
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        sources: Vec<EntityIdV2>,
        result: EntityIdV2,
        #[serde(deserialize_with = "session_curve_edit::replacement::chart_wire")]
        chart: KernelLocalPlaneV2,
        closed: bool,
        #[serde(default, deserialize_with = "session_curve_edit::replacement::bounded")]
        object_ids: Vec<DocumentIdV2>,
    },
    SplitBatch {
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        targets: Vec<EntityIdV2>,
        #[serde(deserialize_with = "session_curve_edit::replacement::bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(
            default,
            deserialize_with = "session_curve_edit::replacement::points_wire"
        )]
        points: Vec<Vec3>,
        #[serde(deserialize_with = "session_curve_edit::replacement::chart_wire")]
        chart: KernelLocalPlaneV2,
        output_prefix: String,
    },
}
impl<'de> Deserialize<'de> for ExactReplacementV2 {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Record;
        impl<'de> serde::de::Visitor<'de> for Record {
            type Value = ExactReplacementV2;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named exact replacement operation")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                a: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                ExactReplacementV2::deserialize(serde::de::value::MapAccessDeserializer::new(a))
            }
        }
        d.deserialize_map(Record)
    }
}
impl Serialize for ExactReplacementV2 {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, s)
    }
}

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "exact replacement",
        reason: reason.into(),
    }
    .into()
}
// Unlike pairwise replacement solvers, Explode is a list of independent
// source replacements. The source vector is bounded by native journal
// capacity; preparation separately counts all actual retirements + outputs.
fn read_explode_sources<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<EntityIdV2>, D::Error> {
    struct Sources;
    impl<'de> serde::de::Visitor<'de> for Sources {
        type Value = Vec<EntityIdV2>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "1 to {MAX_IMPORT_BATCH_BODIES} distinct explode sources")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut a: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < MAX_IMPORT_BATCH_BODIES {
                match a.next_element()? {
                    Some(row) => rows.push(row),
                    None => return Ok(rows),
                }
            }
            if a.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("Explode source history capacity"));
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Sources)
}
fn distinct(ids: &[EntityIdV2]) -> bool {
    ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
}
pub(super) fn trim_nurbs_with_lines(c: &crate::NurbsCurve, cutters: &[&Curve3D], picks: &[Vec3]) -> Result<Vec<Curve3D>> {
    points::trim_nurbs_with_lines(c,cutters,picks)
}

pub(super) type Part = (Vec<EntityIdV2>, Vec<KernelEntityV2>, Vec<DocumentIdV2>);

impl KernelSessionV2 {
    pub(super) fn prepare_exact_replacement(
        &self,
        edit: ExactReplacementV2,
    ) -> Result<Option<EntityEdit>> {
        match edit {
            ExactReplacementV2::FilletCorners { sources, output_prefix, chart, radius } =>
                self.prepare_architect_curve_replacement(sources, output_prefix, Some((chart, radius))),
            ExactReplacementV2::CloseCurve { sources, output_prefix } =>
                self.prepare_architect_curve_replacement(sources, output_prefix, None),
            ExactReplacementV2::ExplodeObjects { sources, output_prefix } =>
                self.prepare_explode_objects(sources, output_prefix, true, true),
            ExactReplacementV2::ExplodeCurves { sources, output_prefix } =>
                self.prepare_explode_curves(sources, output_prefix, true),
            ExactReplacementV2::WireCut { wire, targets, direction, depth, both_sides, keep_all, output_prefix } =>
                self.prepare_wire_cut(wire, targets, direction, depth, both_sides, keep_all, output_prefix),
            ExactReplacementV2::Join {
                sources,
                result,
                chart,
                closed,
                object_ids,
            } => {
                if !(2..=64).contains(&sources.len()) || !distinct(&sources) {
                    return Err(invalid("Join requires two to 64 distinct sources"));
                }
                self.check_exact_edit_access(&sources)?;
                let entity = match self.entity(&sources[0]) {
                    Some(KernelEntityV2::Curve { .. }) => {
                        let native = match linear::joined(self, &sources, closed)? {
                            Some(curve) => Some(curve),
                            None => rational::joined(self, &sources, closed)?,
                        };
                        if let Some(curve) = native {
                            KernelEntityV2::Curve {
                                id: result.clone(),
                                curve,
                            }
                        } else {
                            let e = self
                                .prepare_curve_edits(vec![KernelCurveEditV2::JoinCurvesOriented {
                                    pieces: sources.clone(),
                                    result: result.clone(),
                                    chart,
                                    closed,
                                    allow_reverse: true,
                                    tolerance: GEOMETRY_TOLERANCE,
                                }])?
                                .ok_or_else(|| invalid("Join did not produce a curve"))?;
                            let [delta] = e.records.as_slice() else {
                                return Err(invalid("Join did not produce exactly one result"));
                            };
                            delta
                                .after
                                .as_deref()
                                .ok_or_else(|| invalid("missing joined curve"))?
                                .clone()
                        }
                    }
                    Some(KernelEntityV2::Body { .. }) => {
                        let input = sources
                            .iter()
                            .map(|id| self.body(id))
                            .collect::<Result<Vec<_>>>()?;
                        KernelEntityV2::Body {
                            body: sheets::join(&input, BodyId(result.0))?,
                        }
                    }
                    _ => return Err(invalid("Join requires curves or open sheet bodies")),
                };
                self.finish_exact_replacement(&sources, vec![entity], object_ids)
            }
            ExactReplacementV2::SplitBatch {
                targets,
                cutters,
                points,
                chart,
                output_prefix,
            } => {
                if !(1..=64).contains(&targets.len())
                    || !distinct(&targets)
                    || !distinct(&cutters)
                    || cutters.len() + points.len() == 0
                    || cutters.len() + points.len() > 64
                    || targets.iter().any(|t| cutters.contains(t))
                {
                    return Err(invalid(
                        "Split requires bounded distinct, disjoint targets and cutters",
                    ));
                }
                valid_id(&output_prefix, "split output prefix")?;
                self.check_exact_edit_access(&targets)?;
                self.check_exact_edit_access(&cutters)?;
                let mut parts = Vec::new();
                let mut total = 0;
                for (i, t) in targets.iter().enumerate() {
                    let key = |j: usize| EntityIdV2(format!("{output_prefix}:{i}:{j}"));
                    let obj = self
                        .entity(t)
                        .ok_or_else(|| KernelSessionErrorV2::MissingEntity(t.clone()))?;
                    let outputs = match obj {
                        KernelEntityV2::Curve { curve, .. } => {
                            let mut coords = points.clone();
                            let mut knives = Vec::new();
                            for c in &cutters {
                                match self.entity(c) {
                                    Some(KernelEntityV2::Curve { curve, .. }) => knives.push(curve),
                                    Some(KernelEntityV2::Point { point, .. }) => {
                                        coords.push(*point)
                                    }
                                    Some(KernelEntityV2::Body { body }) => {
                                        coords.push(sheets::intersect_line(curve, body)?)
                                    }
                                    None => {
                                        return Err(KernelSessionErrorV2::MissingEntity(c.clone()))
                                    }
                                }
                            }
                            let pieces = if knives.is_empty() {
                                match curve {
                                    Curve3D::NurbsCurve { curve } => points::split_nurbs(curve,&coords)?,
                                    Curve3D::Line { .. } => points::split_line(curve,&coords)?,
                                    _ => session_curve_edit::replacement::split_curves(curve,&knives,&coords,chart)?,
                                }
                            } else if !coords.is_empty()
                                && matches!(curve, Curve3D::Line { .. })
                            {
                                let pieces = session_curve_edit::replacement::split_curves(
                                    curve,
                                    &knives,
                                    &[],
                                    chart,
                                )?;
                                for p in pieces.into_iter().skip(1) {
                                    let Curve3D::Line { start, .. } = p else {
                                        return Err(invalid("expected a straight split product"));
                                    };
                                    if !coords.contains(&start) {
                                        coords.push(start)
                                    }
                                }
                                points::split_line(curve, &coords)?
                            } else {
                                match session_curve_edit::replacement::split_curves(curve, &knives, &coords, chart) {
                                    Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
                                        if matches!(curve, Curve3D::NurbsCurve { .. })
                                            && knives.iter().all(|c| matches!(c, Curve3D::Line { .. })) =>
                                    {
                                        let Curve3D::NurbsCurve { curve } = curve else { unreachable!() };
                                        RigidPlacement::try_from(tomo_geom::Plane::from(chart)).map_err(BrepV2Error::from)?;
                                        points::split_nurbs_with_lines(curve,&knives,&coords)?
                                    }
                                    other => other?,
                                }
                            };
                            pieces
                                .into_iter()
                                .enumerate()
                                .map(|(j, curve)| KernelEntityV2::Curve { id: key(j), curve })
                                .collect::<Vec<_>>()
                        }
                        KernelEntityV2::Body { body } => {
                            if cutters.len() != 1 || !points.is_empty() {
                                return Err(invalid(
                                    "body split requires exactly one solid or planar sheet cutter",
                                ));
                            }
                            let cutter = self.body(&cutters[0])?;
                            let ids = [BodyId(key(0).0), BodyId(key(1).0)];
                            if cutter
                                .shells
                                .iter()
                                .any(|s| s.kind == crate::brep::v2::ShellKind::Open)
                            {
                                let plane = sheets::cutter_plane(body, cutter)?;
                                let split = edit::split_plane(
                                    body,
                                    plane,
                                    ids[0].clone(),
                                    ids[1].clone(),
                                    crate::brep::v2::FaceId(format!("{output_prefix}:{i}:section")),
                                    GEOMETRY_TOLERANCE,
                                )?;
                                vec![
                                    KernelEntityV2::Body {
                                        body: split.negative,
                                    },
                                    KernelEntityV2::Body {
                                        body: split.positive,
                                    },
                                ]
                            } else {
                                // Native Split can generate more than one
                                // disconnected outside or inside component.
                                // Keep the complete ordered set. Prefix slots
                                // 0/1 remain the original outside/inside
                                // convention; remaining slots use native
                                // component order, never temporary ID spelling.
                                let mut products=self.solid_split_geometry(body,cutter,ids[1].clone())?
                                    .ok_or_else(||invalid("no independent solid products"))?.bodies;
                                let outside=products.iter().position(|p|p.id==body.id)
                                    .ok_or_else(||invalid("missing original outside solid product"))?;
                                let a=products.remove(outside);
                                let inside=products.iter().position(|p|p.id==ids[1])
                                    .ok_or_else(||invalid("missing first inside solid product"))?;
                                let b=products.remove(inside);
                                let ordered=std::iter::once(a).chain(std::iter::once(b)).chain(products);
                                ordered.enumerate().map(|(j,product)|{
                                    let dest=BodyId(key(j).0);
                                    let body=if product.id==dest {
                                        validate::validate(&product,GEOMETRY_TOLERANCE)?;
                                        product
                                    } else {
                                        transform::copy_body(&product,dest,GEOMETRY_TOLERANCE)?.body
                                    };
                                    Ok(KernelEntityV2::Body{body})
                                }).collect::<Result<Vec<_>>>()?
                            }
                        }
                        _ => return Err(invalid("cannot split zero-dimensional target")),
                    };
                    total += outputs.len();
                    if outputs.len() < 2 || total > 256 {
                        return Err(invalid(
                            "expected 2 or more results per target and at most 256 per command",
                        ));
                    }
                    parts.push((vec![t.clone()], outputs, vec![]));
                }
                self.finish_replacement_parts(parts)
            }
        }
    }

    pub(super) fn prepare_explode_curves(
        &self, sources: Vec<EntityIdV2>, prefix: String, rational: bool,
    ) -> Result<Option<EntityEdit>> {
        self.prepare_explode_objects(sources, prefix, rational, false)
    }

    fn prepare_explode_objects(&self, sources: Vec<EntityIdV2>, prefix: String, rational: bool, include_bodies: bool) -> Result<Option<EntityEdit>> {
        if sources.len() > MAX_IMPORT_BATCH_BODIES {
            return Err(invalid("Explode source history capacity"));
        }
        if sources.is_empty() || !distinct(&sources) {
            return Err(invalid("Explode requires distinct sources"));
        }
        valid_id(&prefix, "explode output prefix")?;
        let mut parts = Vec::new();
        let mut changed = Vec::new();
        // Cold replay charges both inserted segments and each retired source.
        let mut records_left = MAX_IMPORT_BATCH_BODIES;
        for (i, source) in sources.iter().cloned().enumerate() {
            if include_bodies {
                if let Some(KernelEntityV2::Body { body }) = self.entity(&source) {
                    if body.faces.len()<=1 { continue; }
                    records_left = records_left.checked_sub(1+body.faces.len()).ok_or_else(||invalid("Explode exceeds native history batch capacity"))?;
                    let sheets = body.faces.iter().enumerate().map(|(j,face)| {
                        let extracted=super::super::edit_subobject::extract_face(body,&face.id,BodyId(format!("{prefix}:{i}:{j}")),Vec3::zero(),GEOMETRY_TOLERANCE)?;
                        Ok(KernelEntityV2::Body {body:extracted})
                    }).collect::<Result<Vec<_>>>()?;
                    changed.push(source.clone());parts.push((vec![source],sheets,vec![]));
                    continue;
                }
            }
            let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) = self.entity(&source) else {
                if self.entity(&source).is_none() { return Err(KernelSessionErrorV2::MissingEntity(source)); }
                continue; // A line, conic, point or body is not a polyline.
            };
            let curves = if curve.degree == 1 {
                // Preserve the established exact polyline path, including
                // non-unit weights and periodic seams.
                curve.control_points.windows(2).enumerate()
                    .filter(|(j, poles)| curve.knots[j + 1] < curve.knots[j + 2] && poles[0].pos != poles[1].pos)
                    .take(MAX_IMPORT_BATCH_BODIES)
                    .map(|(_, poles)| Curve3D::Line { start: poles[0].pos, end: poles[1].pos })
                    .collect::<Vec<_>>()
            } else if rational {
                crate::curve_ops_r6::nurbs_explode_c0(curve)
                    .map_err(BrepV2Error::from)?
                    .into_iter().map(|curve| Curve3D::NurbsCurve { curve }).collect()
            } else { continue; };
            let segments = curves.into_iter().enumerate().map(|(j, curve)| KernelEntityV2::Curve {
                id: EntityIdV2(format!("{prefix}:{i}:{j}")),
                curve,
            }).collect::<Vec<_>>();
            if segments.len() > 1 {
                records_left = records_left.checked_sub(1 + segments.len())
                    .ok_or_else(|| invalid("Explode exceeds the native history batch capacity"))?;
                changed.push(source.clone());
                parts.push((vec![source], segments, vec![]));
            }
        }
        if parts.is_empty() { return Ok(None); }
        self.check_exact_edit_access(&changed)?;
        self.preflight_explode_parts(sources, prefix, include_bodies, &parts, MAX_IMPORT_BATCH_BODIES - records_left)?;
        self.finish_replacement_parts_with_policy(parts, MAX_IMPORT_BATCH_BODIES, false, include_bodies)
    }

    pub(super) fn check_exact_edit_access(&self, ids: &[EntityIdV2]) -> Result<()> {
        let Some(g) = self.document_graph() else {
            return Ok(());
        };
        let selected = ids.iter().collect::<BTreeSet<_>>();
        for r in &g.objects {
            if let DocumentGeometryV2::SessionEntity { id } = &r.geometry {
                if !selected.contains(id) {
                    continue;
                }
                let state = session_document::effective_layer_state(g, &r.layer)?;
                if r.mode != DocumentObjectModeV2::Normal
                    || r.owner != DocumentOwnerV2::Model
                    || !state.visible
                    || state.locked
                {
                    return Err(invalid(
                        "hidden, locked or definition-owned target or cutter",
                    ));
                }
            }
        }
        Ok(())
    }
    pub(super) fn finish_exact_replacement(
        &self,
        sources: &[EntityIdV2],
        outputs: Vec<KernelEntityV2>,
        object_ids: Vec<DocumentIdV2>,
    ) -> Result<Option<EntityEdit>> {
        self.finish_replacement_parts(vec![(sources.to_vec(), outputs, object_ids)])
    }
    pub(super) fn finish_replacement_parts(&self, parts: Vec<Part>) -> Result<Option<EntityEdit>> {
        self.finish_replacement_parts_with_limit(parts, 256)
    }
    pub(super) fn finish_replacement_parts_with_limit(&self, parts: Vec<Part>, output_limit: usize) -> Result<Option<EntityEdit>> {
        self.finish_replacement_parts_with_policy(parts,output_limit,false,false)
    }
    /// A single merged surface takes the first picked root's properties and
    /// replaces the inputs in every owning group. Other replacement commands
    /// keep their existing strict metadata compatibility contract.
    pub(super) fn finish_surface_merge_replacement(&self,sources:&[EntityIdV2],output:KernelEntityV2,object_ids:Vec<DocumentIdV2>)->Result<Option<EntityEdit>> {
        self.finish_replacement_parts_with_policy(vec![(sources.to_vec(),vec![output],object_ids)],1,true,false)
    }
    fn finish_replacement_parts_with_policy(&self,parts:Vec<Part>,output_limit:usize,prefer_selected_metadata:bool, preserve_split_face_materials:bool)->Result<Option<EntityEdit>> {
        let mut graph = self.document_graph().cloned();
        let mut records = Vec::new();
        let mut ids = BTreeSet::new();
        let mut uuid_seed = self.revision & 0xffff_ffff;
        let mut used_uuids = self.allocated_document.clone();
        let mut any_linked = false;
        for (src, outputs, explicit) in parts {
            if src.is_empty()
                || src.len() > 256
                || !distinct(&src)
                || outputs.is_empty()
                || outputs.len() > output_limit
            {
                return Err(invalid("invalid replacement arity"));
            }
            let out_ids = outputs.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
            let output_faces = if preserve_split_face_materials {outputs.iter().map(|e|e.body().map(|b|b.faces.iter().map(|f|f.id.0.clone()).collect::<BTreeSet<_>>()).unwrap_or_default()).collect::<Vec<_>>()}else{Vec::new()};
            let inserts = self.prepare_entity_batch(outputs.into_iter())?;
            for id in src.iter().chain(&out_ids) {
                if !ids.insert(id.clone()) {
                    return Err(invalid("duplicate or reused replacement ID"));
                }
            }
            for id in &src {
                let before = self
                    .entities
                    .get(id)
                    .cloned()
                    .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
                records.push(RecordDelta {
                    id: id.clone(),
                    before: Some(before),
                    after: None,
                });
            }
            records.extend(inserts.records);
            let Some(g) = graph.as_mut() else {
                if !explicit.is_empty() {
                    return Err(invalid("loose replacement has document output IDs"));
                }
                continue;
            };
            let source_set: BTreeSet<_> = src.iter().collect();
            let linked:Vec<_>=g.objects.iter().filter(|r|matches!(&r.geometry,DocumentGeometryV2::SessionEntity{id} if source_set.contains(id))).cloned().collect();
            let first=if prefer_selected_metadata {linked.iter().find(|r|matches!(&r.geometry,DocumentGeometryV2::SessionEntity{id} if Some(id)==src.first()))}else{linked.first()};
            let Some(first) = first else {
                if prefer_selected_metadata && !linked.is_empty() {return Err(invalid("MergeSrf requires consistent document ownership of both surfaces"));}
                if !explicit.is_empty() {
                    return Err(invalid("loose replacement has document output IDs"));
                }
                continue;
            };
            any_linked = true;
            if linked.len() != src.len()
                || (!explicit.is_empty() && explicit.len() != out_ids.len())
            {
                return Err(invalid(
                    "mixed graph ownership or wrong authored output count",
                ));
            }
            if g.source_omissions
                .iter()
                .any(|o| o.type_code != 0x10000026 || o.byte_length != 12)
                || g.source_omissions.len() > 1
            {
                return Err(invalid("incomplete authored graph cannot be rewritten"));
            }
            let membership = |id: &DocumentIdV2| {
                g.groups
                    .iter()
                    .filter(|x| x.members.contains(id))
                    .map(|x| &x.id)
                    .collect::<Vec<_>>()
            };
            for row in &linked {
                let layer = session_document::effective_layer_state(g, &row.layer)?;
                if !matches!(row.owner, DocumentOwnerV2::Model)
                    || row.mode != DocumentObjectModeV2::Normal
                    || !layer.visible
                    || layer.locked
                    || (!prefer_selected_metadata && (row.layer != first.layer
                        || row.material != first.material
                        || row.material_source != first.material_source
                        || membership(&row.id) != membership(&first.id)))
                {
                    return Err(invalid("Join/Split requires visible editable roots and compatible layer, material and groups"));
                }
            }
            let retired: BTreeSet<_> = linked.iter().map(|r| r.id.clone()).collect();
            let mut new_ids = Vec::new();
            for (i, entity_id) in out_ids.into_iter().enumerate() {
                let uuid = if explicit.is_empty() {
                    loop {
                        uuid_seed += 1;
                        let id = DocumentIdV2(format!("4d315250-0000-4000-8000-{uuid_seed:012x}"));
                        if used_uuids.insert(id.clone()) {
                            break id;
                        }
                    }
                } else {
                    let id = explicit[i].clone();
                    if !used_uuids.insert(id.clone()) {
                        return Err(invalid("document output UUID already reserved"));
                    };
                    id
                };
                let mut row = first.clone();
                row.id = uuid.clone();
                row.geometry = DocumentGeometryV2::SessionEntity { id: entity_id };
                g.objects.push(row);
                if preserve_split_face_materials {
                    for material in &mut g.materials {
                        let transferred=material.face_bindings.iter().filter(|(owner,face)|retired.contains(owner)&&output_faces[i].contains(face)).map(|(_,face)|(uuid.clone(),face.clone())).collect::<Vec<_>>();
                        material.face_bindings.extend(transferred);
                    }
                }
                new_ids.push(uuid);
            }
            if preserve_split_face_materials { for material in &mut g.materials {material.face_bindings.retain(|(owner,_)|!retired.contains(owner));} }
            g.objects.retain(|r| !retired.contains(&r.id));
            for group in &mut g.groups {
                if let Some(idx) = group.members.iter().position(|id| retired.contains(id)) {
                    group.members.retain(|id| !retired.contains(id));
                    group.members.splice(idx..idx, new_ids.clone());
                }
            }
        }
        let document = if any_linked {
            let g = ValidatedDocumentV2::build(
                graph.ok_or_else(|| invalid("missing replacement graph"))?,
            )?;
            self.check_document_id_reservation(g.graph())?;
            let mut live: BTreeSet<_> = self.entities.keys().cloned().collect();
            for r in &records {
                if r.after.is_some() {
                    live.insert(r.id.clone());
                } else {
                    live.remove(&r.id);
                }
            }
            session_document::verify_live_bindings(&g, &live)?;
            Some(Arc::new(g))
        } else {
            None
        };
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document_before: document.as_ref().and(self.document.clone()),
            document,
            document_mutation: any_linked,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}

#[cfg(test)]
#[path = "session_exact_replace_tests.rs"]
mod tests;
