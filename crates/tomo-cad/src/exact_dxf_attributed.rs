//! Bounded opt-in physical attributed INSERT traversal. Native geometry only;
//! attribute/definition records remain evidence and do not become curve entities.
use super::*;
use source_audit::{canonical_handle, owner, AttributedInsert};

impl Reader<'_, '_> {
    pub(super) fn expand_attributed(
        &mut self,
        roots: &[Record<'_, '_>],
        authored: &[AttributedInsert],
        owners: &BTreeMap<String, String>,
    ) -> P<()> {
        if authored.is_empty() {
            return Ok(());
        }
        let records: BTreeMap<_, _> = roots.iter().copied().map(|row| (row.0.line, row)).collect();
        let indices: BTreeMap<_, _> = self
            .report
            .source_records
            .iter()
            .enumerate()
            .filter(|(_, row)| row.occurrence_path.is_empty())
            .map(|(i, row)| (row.line, i))
            .collect();
        for a in authored {
            let i = *indices
                .get(&a.source.line)
                .ok_or_else(|| syntax(a.source.line, "unmatched attributed INSERT"))?;
            let proof = self.attributed_pose(&records, a, i, owners);
            let (name, pose) = match proof {
                Ok(p) => p,
                Err(e) => {
                    self.omit(i, e);
                    continue;
                }
            };
            // Append after the entire ordinary traversal to preserve every old curve/source ordinal.
            let first_row = self.report.source_records.len();
            let first_curve = self.report.curves.len();
            let layer = self.report.source_records[i].layer.clone();
            let mut valid = true;
            for &child in &self.blocks[&name].rows {
                self.visit(child, pose, &layer, &[i + 1])?;
                let row =
                    self.report.source_records.last_mut().ok_or_else(|| {
                        syntax(child.0.line, "missing attributed block leaf record")
                    })?;
                if child.0.value == "ATTDEF" {
                    row.reason = Some(
                        "source ATTDEF retained as annotation evidence, not imported geometry"
                            .into(),
                    );
                } else if row.disposition != "accepted" || row.accepted_segments == 0 {
                    valid = false;
                    break;
                }
            }
            if !valid {
                self.report.source_records.truncate(first_row);
                self.report.curves.truncate(first_curve);
                self.omit(i, "attributed block contains uncertified geometry");
                continue;
            }
            self.report.source_records[i].disposition = "expanded".into();
            self.report.source_records[i].reason = None;
            self.used.insert(name);
        }
        Ok(())
    }

    fn attributed_pose(
        &self,
        records: &BTreeMap<usize, Record<'_, '_>>,
        a: &AttributedInsert,
        i: usize,
        owners: &BTreeMap<String, String>,
    ) -> R<(String, Pose)> {
        let &(r, raw) = records
            .get(&a.source.line)
            .ok_or(invalid("missing physical attributed INSERT"))?;
        let &(end, end_raw) = records
            .get(&a.seqend.line)
            .ok_or(invalid("missing physical SEQEND"))?;
        let f = entity_geometry_fields(raw)?;
        let ef = entity_geometry_fields(end_raw)?;
        let raw_layer = scalar(&f, 8)?.unwrap_or("0");
        let expected_layer =
            decoded_name(raw_layer).ok_or(invalid("invalid attributed INSERT layer"))?;
        if r.value != "INSERT"
            || end.value != "SEQEND"
            || integer(&f, 66, Some(0))? != 1
            || integer(&f, 70, Some(1))? != 1
            || integer(&f, 71, Some(1))? != 1
            || self.report.source_records[i].layer != expected_layer
            || !self.layers.contains(&expected_layer.to_ascii_uppercase())
        {
            return Err(invalid("uncertified attributed INSERT scope"));
        }
        require_model_space(&f)?;
        let parent = a
            .raw_owner
            .as_deref()
            .ok_or(invalid("missing attributed INSERT owner"))?;
        let model_owner = self
            .blocks
            .get("*MODEL_SPACE")
            .and_then(|b| b.owner.as_deref())
            .and_then(|o| canonical_handle(o, r.line).ok());
        if model_owner.as_deref() != Some(parent) || owners.get("*MODEL_SPACE").map(String::as_str) != Some(parent) || a.attributes.iter().any(|x| {
            !matches!(x.raw_owner.as_deref(), Some(o) if o == parent || o == a.source.handle.as_str())
                || !self.layers.contains(&x.layer.to_ascii_uppercase())
        }) || owner(&ef, end.line).ok().flatten().as_deref() != Some(a.source.handle.as_str()) {
            return Err(invalid("uncertified attributed INSERT ownership or layer"));
        }
        let name = a.block_name.to_ascii_uppercase();
        // Layout definitions are not model-space component prototypes.
        if name.starts_with("*PAPER_SPACE") || name.starts_with("*MODEL_SPACE") {
            return Err(invalid(
                "reserved layout block cannot be expanded as attributed model geometry",
            ));
        }

        let b = self
            .blocks
            .get(&name)
            .filter(|b| !b.external)
            .ok_or(invalid("unsupported attributed INSERT definition"))?;
        let block_owner = b
            .owner
            .as_deref()
            .and_then(|o| canonical_handle(o, r.line).ok())
            .ok_or(invalid("missing attributed block owner"))?;
        if owners.get(&name) != Some(&block_owner) {
            return Err(invalid(
                "attributed block owner does not match its BLOCK_RECORD",
            ));
        }
        let mut tags = BTreeSet::new();
        let mut geometries = 0;
        for &(m, raw) in &b.rows {
            let f = entity_geometry_fields(raw)?;
            if owner(&f, m.line).ok().flatten().as_deref() != Some(block_owner.as_str()) {
                return Err(invalid("attributed definition owner mismatch"));
            }
            match m.value {
                "ATTDEF" => {
                    let tag = scalar(&f, 2)?
                        .and_then(decoded_name)
                        .ok_or(invalid("missing ATTDEF tag"))?;
                    if integer(&f, 70, Some(0))? != 0 || !tags.insert(tag.to_ascii_uppercase()) {
                        return Err(invalid("unsupported or duplicate ATTDEF tag"));
                    }
                }
                "LINE" | "ARC" | "CIRCLE" | "LWPOLYLINE" => geometries += 1,
                _ => return Err(invalid("unsupported leaf in attributed block")),
            }
        }
        let mut actual = BTreeSet::new();
        if geometries == 0
            || a.attributes
                .iter()
                .any(|a| !actual.insert(a.tag.to_ascii_uppercase()))
            || actual != tags
        {
            return Err(invalid("attributed INSERT tags do not match definition"));
        }
        let normal = oriented_normal(&f)?;
        let scale = Vec3::new(
            optional(&f, 41, 1.)?,
            optional(&f, 42, 1.)?,
            optional(&f, 43, 1.)?,
        );
        let angle = optional(&f, 50, 0.)?;
        if normal != Vec3::unit_z()
            || scale.x.abs() != 1.
            || scale.y.abs() != 1.
            || scale.z != 1.
            || angle.rem_euclid(90.) != 0.
        {
            return Err(invalid(
                "unsupported attributed INSERT transform (requires planar cardinal unit placement)",
            ));
        }
        let pose = Pose::insert(
            normal,
            metric_point(point(&f, 10)?, self.scale)?,
            b.base,
            scale,
            angle,
        )?;
        Ok((name, pose))
    }
}

pub(super) fn block_record_owners(rows: &[TextPair<'_>]) -> P<BTreeMap<String, String>> {
    let mut handles = BTreeSet::new();
    let mut out = BTreeMap::new();
    let mut table: Option<String> = None;
    let mut saw = false;
    for (r, raw) in records(rows)? {
        match r.value {
            "TABLE" => {
                if table.is_some() {
                    return Err(syntax(r.line, "nested TABLE declaration").into());
                }
                let f = entity_geometry_fields(raw)
                    .map_err(|_| syntax(r.line, "invalid TABLE fields"))?;
                let kind = scalar(&f, 2).map_err(|_| syntax(r.line, "ambiguous TABLE name"))?;
                let kind = kind.ok_or_else(|| syntax(r.line, "missing TABLE name"))?;
                if kind.eq_ignore_ascii_case("BLOCK_RECORD") {
                    if saw {
                        return Err(syntax(r.line, "duplicate BLOCK_RECORD TABLE").into());
                    }
                    saw = true;
                    let raw_handle = scalar(&f, 5)
                        .map_err(|_| syntax(r.line, "ambiguous BLOCK_RECORD TABLE handle"))?;
                    let id = raw_handle
                        .and_then(|h| canonical_handle(h, r.line).ok())
                        .ok_or_else(|| syntax(r.line, "invalid BLOCK_RECORD TABLE handle"))?;
                    handles.insert(id.clone());
                    table = Some(id);
                } else {
                    table = Some(String::new());
                }
            }
            "ENDTAB" => {
                if table.take().is_none() {
                    return Err(syntax(r.line, "orphan ENDTAB").into());
                }
            }
            "BLOCK_RECORD" => {
                let tab = table
                    .as_deref()
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| syntax(r.line, "BLOCK_RECORD outside its TABLE"))?;
                let f = entity_geometry_fields(raw)
                    .map_err(|_| syntax(r.line, "invalid BLOCK_RECORD fields"))?;
                if owner(&f, r.line).ok().flatten().as_deref() != Some(tab) {
                    return Err(syntax(r.line, "BLOCK_RECORD owner disagrees with TABLE").into());
                }
                let name = scalar(&f, 2)
                    .map_err(|_| syntax(r.line, "ambiguous BLOCK_RECORD name"))?
                    .and_then(decoded_name)
                    .ok_or_else(|| syntax(r.line, "missing BLOCK_RECORD name"))?
                    .to_ascii_uppercase();
                let id = scalar(&f, 5)
                    .map_err(|_| syntax(r.line, "ambiguous BLOCK_RECORD handle"))?
                    .and_then(|x| canonical_handle(x, r.line).ok())
                    .ok_or_else(|| syntax(r.line, "missing BLOCK_RECORD handle"))?;
                if !handles.insert(id.clone()) || out.insert(name, id).is_some() {
                    return Err(syntax(r.line, "duplicate BLOCK_RECORD name or handle").into());
                }
            }
            _ if table.as_deref().is_some_and(|t| !t.is_empty()) => {
                return Err(syntax(r.line, "non-BLOCK_RECORD member of BLOCK_RECORD TABLE").into());
            }
            _ => {}
        }
    }
    if table.is_some() || !out.contains_key("*MODEL_SPACE") {
        return Err(syntax(1, "missing model-space BLOCK_RECORD or unterminated TABLE").into());
    }
    Ok(out)
}
