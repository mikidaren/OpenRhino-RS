//! Read-only model-space label and INSERT occurrence locations in original source units.
//! Reuse exact DXF framing, block definitions, OCS and affine placement. A label
//! or an attribute is source evidence, never a geometry import or measured fact.
use super::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct LabelSourceKey {
    pub line: usize,
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array_cell: Option<crate::model::CadInsertCell>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DxfLabelLocator {
    pub kind: String,
    pub source: LabelSourceKey,
    pub occurrence_path: Vec<LabelSourceKey>,
    pub authored_layer: String,
    pub effective_layer: String,
    pub block_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_insert_array: Option<crate::model::CadInsertArray>,
    pub raw_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_encoding: Option<DxfTextEncodingEvidence>,
    pub display_text: Option<String>,
    pub attribute_tag: Option<String>,
    pub attribute_binding: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_attribute_sequence_owner_basis: Option<&'static str>,
    pub source_insertion_xyz: Option<[f64; 3]>,
    pub source_alignment_xyz: Option<[f64; 3]>,
    pub anchor_group: Option<i32>,
    pub source_local_anchor_xyz: Option<[f64; 3]>,
    pub source_world_anchor_xyz: Option<[f64; 3]>,
    pub nominal_world_anchor_metres: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction_evidence: Option<LabelDirectionEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimension_evidence: Option<DimensionSourceEvidence>,
    pub locator_state: &'static str,
    pub expansion_state: Option<&'static str>,
}

/// Authored direction only, not a glyph box, measured distance or semantic axis.
#[derive(Debug, Clone, Serialize)]
pub struct LabelDirectionEvidence {
    pub raw_group50_values: Vec<f64>,
    pub source_direction_basis: &'static str,
    pub world_text_or_baseline_direction: Option<[f64; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DimensionSourceEvidence {
    pub raw_type_flags: Option<usize>,
    pub subtype: Option<usize>,
    pub source_definition_point_10: Option<[f64; 3]>,
    pub source_extension_point_13: Option<[f64; 3]>,
    pub source_extension_point_14: Option<[f64; 3]>,
    pub world_definition_point_10: Option<[f64; 3]>,
    pub world_extension_point_13: Option<[f64; 3]>,
    pub world_extension_point_14: Option<[f64; 3]>,
    pub raw_group50_values: Vec<f64>,
    pub raw_text_rotation_group53: Option<f64>,
    pub world_dimension_line_direction: Option<[f64; 3]>,
    pub direction_basis: &'static str,
    pub measurement_verified: bool,
}

fn raw_angles(fields: &[Field]) -> Vec<f64> {
    fields.iter().filter(|p| p.0 == 50)
        .filter_map(|p| number(&p.1, 50).ok()).collect()
}
fn subclass<'a>(fields: &'a [Field], name: &str) -> Option<&'a [Field]> {
    let start=fields.iter().position(|f| f.0==100 && f.1==name)? + 1;
    let end=fields.iter().enumerate().skip(start)
        .find(|(_,f)| f.0==100 || f.0==101).map_or(fields.len(), |(i,_)|i);
    Some(&fields[start..end])
}
fn ocs_direction(fields: &[Field], angle: f64) -> Option<Vec3> {
    let pose=Pose::insert(oriented_normal(fields).ok()?, Vec3::zero(), Vec3::zero(),
                         Vec3::new(1., 1., 1.), angle).ok()?;
    Some(pose.direction(Vec3::unit_x()))
}
fn world_direction(parent: Pose, direction: Option<Vec3>) -> Option<[f64; 3]> {
    direction.and_then(|v| normalized(parent.direction(v))).map(components)
}
/// Resolve the entity's own MTEXT baseline in the containing drawing/block.
/// The display reader and the source locator share this interpretation;
/// block placements are applied only by their existing affine pipelines.
pub(crate) fn mtext_direction(fields: &[Field]) -> (&'static str, Option<Vec3>) {
    let fields = subclass(fields, "AcDbMText").unwrap_or(fields);
    // R2018 embedded column records are not primary MTEXT orientation tags.
    let end = fields.iter().position(|p| p.0 == 101).unwrap_or(fields.len());
    let fields = &fields[..end];
    if fields.iter().any(|p| matches!(p.0, 11 | 21 | 31)) {
        // Use the authored WCS baseline as in actual interoperable DXF
        // producers; retain conflicting group 50 tags in source evidence.
        // The direction must be a valid nonzero vector.
        return ("mtext_authored_wcs_group11", point(fields, 11).ok().and_then(normalized));
    }
    let Some(angle) = optional(fields, 50, 0.).ok() else {
        return ("mtext_direction_unresolved", None);
    };
    let authored_angle = fields.iter().any(|p| p.0 == 50);
    if authored_angle && fields.iter().any(|p| matches!(p.0, 75 | 76 | 78 | 79)) {
        // A legacy column payload may reuse group 50. Without a direction
        // vector its role is ambiguous, not an angle we can claim as evidence.
        return ("mtext_direction_unresolved", None);
    }
    let basis = if authored_angle { "mtext_ocs_group50_degrees" } else { "mtext_ocs_default_direction" };
    (basis, ocs_direction(fields, angle))
}
fn label_direction(kind: &str, f: &[Field], anchors: &[Field], parent: Pose)
    -> Option<LabelDirectionEvidence>
{
    let (basis, direction) = match kind {
        "TEXT" | "ATTRIB" | "ATTDEF" => {
            let text = subclass(f,"AcDbText").unwrap_or(f);
            let justification = integer(anchors,72,Some(0)).ok();
            if matches!(justification, Some(3 | 5)) {
                let v=point(anchors,10).ok().zip(point(anchors,11).ok()).map(|(a,b)| b-a)
                    .and_then(|p| {
                        let pose=Pose::insert(oriented_normal(anchors).ok()?,Vec3::zero(),Vec3::zero(),Vec3::new(1.,1.,1.),0.).ok()?;
                        Some(pose.direction(p))
                    });
                ("aligned_or_fit_authored_points",v)
            } else {
                let angle=optional(text,50,0.).ok();
                ("text_ocs_group50_or_dxf_default", angle.and_then(|a|ocs_direction(anchors,a)))
            }
        }
        "MTEXT" => mtext_direction(f),
        _ => return None,
    };
    Some(LabelDirectionEvidence {
        raw_group50_values:raw_angles(f),
        source_direction_basis:basis,
        world_text_or_baseline_direction:world_direction(parent,direction),
    })
}
fn dimension_direction(f: &[Field], parent: Pose) -> DimensionSourceEvidence {
    // Group 70 of AcDbDimension, not a similarly numbered subtype field.
    let common=subclass(f,"AcDbDimension").unwrap_or(f);
    let flags=integer(common,70,None).ok();
    let subtype=flags.map(|v|v&15);
    let (p10,p13,p14)=(point(f,10).ok(),point(f,13).ok(),point(f,14).ok());
    let (basis,direction)=match subtype {
        Some(1) => ("aligned_wcs_extension_definition_points",p13.zip(p14).map(|(a,b)|b-a)),
        Some(0) => ("rotated_linear_ocs_group50_or_dxf_default",optional(f,50,0.).ok().and_then(|v|ocs_direction(f,v))),
        _ => ("dimension_line_direction_unresolved_for_subtype",None)
    };
    let world=|p:Option<Vec3>|p.and_then(|v|parent.point(v).ok()).map(components);
    DimensionSourceEvidence {
        raw_type_flags:flags,subtype,
        source_definition_point_10:p10.map(components),
        source_extension_point_13:p13.map(components),
        source_extension_point_14:p14.map(components),
        world_definition_point_10:world(p10),
        world_extension_point_13:world(p13),
        world_extension_point_14:world(p14),
        raw_group50_values:raw_angles(f),
        raw_text_rotation_group53:real(common,53).ok(),
        world_dimension_line_direction:world_direction(parent,direction),
        direction_basis:basis,measurement_verified:false,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DxfLabelLocatorPage {
    pub schema: &'static str,
    pub source_insunits: Option<i32>,
    pub resolved_units: Option<crate::CadUnits>,
    pub metres_per_source_unit: Option<f64>,
    pub coordinates: &'static str,
    pub measurement_verified: bool,
    pub model_space_only: bool,
    pub omitted_or_unexpanded_branches: usize,
    pub page_offset: usize,
    pub page_limit: usize,
    pub eligible: usize,
    pub next_offset: Option<usize>,
    pub rows: Vec<DxfLabelLocator>,
}

fn key(r: &TextPair<'_>, fields: &[Field]) -> LabelSourceKey {
    LabelSourceKey {
        line: r.line,
        handle: scalar(fields, 5).ok().flatten().map(str::to_owned),
        array_cell: None,
    }
}
// Autodesk DXF: non-left/non-baseline TEXT uses the second alignment point
// (group 11); ATTRIB/ATTDEF use vertical justification group 74 instead of 73.
fn anchor_group(kind: &str, fields: &[Field]) -> Option<i32> {
    if matches!(kind, "TEXT" | "ATTRIB" | "ATTDEF") {
        let h = integer(fields, 72, Some(0)).ok()?;
        let vertical_code = if kind == "TEXT" { 73 } else { 74 };
        let v = integer(fields, vertical_code, Some(0)).ok()?;
        if !(0..=5).contains(&h) || !(0..=3).contains(&v) {
            return None;
        }
        return Some(if h != 0 || v != 0 { 11 } else { 10 });
    }
    if kind == "DIMENSION" && scalar(fields, 11).ok().flatten().is_some() {
        return Some(11);
    }
    Some(10)
}
// Some authored ATTRIB/ATTDEF records repeat the inherited text groups
// in the attribute subclass. Preserve the AcDbText alignment, not a later
// repeated zero justification or an embedded multiline direction vector.
// A genuinely conflicting duplicate coordinate remains unlocated.
fn attribute_subclass_anchor_fields(kind: &str, fields: &[Field]) -> Option<Vec<Field>> {
    let subclass = match kind {
        "ATTRIB" => "AcDbAttribute",
        "ATTDEF" => "AcDbAttributeDefinition",
        _ => return None,
    };
    let text_start = fields.iter().position(|p| p.0 == 100 && p.1 == "AcDbText")?;
    let attr_start = fields.iter().enumerate().skip(text_start + 1)
        .find(|(_, p)| p.0 == 100).map(|(i, _)| i)?;
    if fields[attr_start].1 != subclass {
        return None;
    }
    let end = fields.iter().enumerate().skip(attr_start + 1)
        .find(|(_, p)| p.0 == 100 || p.0 == 101).map_or(fields.len(), |(i, _)| i);
    let text = &fields[text_start + 1..attr_start];
    let attr = &fields[attr_start + 1..end];
    const CODES: [i32; 11] = [10,20,30,11,21,31,72,74,210,220,230];
    let mut result = fields.iter().filter(|p| !CODES.contains(&p.0)).cloned().collect::<Vec<_>>();
    for code in CODES {
        let a = scalar(text, code).ok()?;
        let b = scalar(attr, code).ok()?;
        let chosen = match (a, b) {
            (Some(a), Some(b)) => {
                let x = a.parse::<f64>().ok()?;
                let y = b.parse::<f64>().ok()?;
                if !x.is_finite() || !y.is_finite() {
                    return None;
                }
                // Inherited nonzero horizontal justification can coexist
                // with the repeated default in an exported attribute record.
                if x != y && !(code == 72 && x != 0. && y == 0.) {
                    return None;
                }
                Some(a)
            }
            (a, b) => a.or(b),
        };
        if let Some(value) = chosen {
            result.push((code, value.to_owned()));
        }
    }
    Some(result)
}

fn insertion_ocs(fields: &[Field], p: Vec3) -> R<Vec3> {
    Pose::insert(
        oriented_normal(fields)?,
        p,
        Vec3::zero(),
        Vec3::new(1., 1., 1.),
        0.,
    )?
    .point(Vec3::zero())
}
fn label_text(kind: &str, raw: &[TextPair<'_>], lines: &[&str]) -> Option<String> {
    let normalized = source_audit::normalized_annotation_fields(raw, lines).ok()?;
    let standard = crate::model::drawing_standard_fields(&normalized).ok()?;
    let last = standard.iter().find(|(code, _)| *code == 1);
    if kind == "MTEXT" {
        let mut text = String::new();
        for (_, part) in standard.iter().filter(|(code, _)| *code == 3) {
            text.push_str(part);
        }
        if let Some((_, last)) = last {
            text.push_str(last);
        }
        return Some(text);
    }
    last.map(|(_, text)| text.clone())
}

struct LocatorReader<'a, 'b> {
    blocks: &'a BTreeMap<String, Block<'a, 'b>>,
    lines: &'a [&'b str],
    block_record_handles: &'a BTreeSet<String>,
    scale: Option<f64>,
    offset: usize,
    limit: usize,
    visited: usize,
    expansion_mode: ExpansionMode,
    eligible: usize,
    omissions: usize,
    active: BTreeSet<String>,
    page: Vec<DxfLabelLocator>,
}

impl LocatorReader<'_, '_> {
    fn emit(&mut self, row: DxfLabelLocator) -> P<()> {
        if self.eligible >= self.offset && self.page.len() < self.limit {
            reserve_profile(&mut self.page, 1, "expanded source label locators")?;
            self.page.push(row);
        }
        self.eligible = self.eligible.checked_add(1).ok_or(ExactDxfProfileError::Allocation("label count overflow"))?;
        Ok(())
    }

    fn locator(
        &self,
        r: &TextPair<'_>,
        raw: &[TextPair<'_>],
        f: &[Field],
        parent: Pose,
        parent_layer: &str,
        path: &[LabelSourceKey],
        attribute_binding: Option<&'static str>,
    ) -> DxfLabelLocator {
        let kind = r.value;
        let authored_layer = scalar(f, 8).ok().flatten().unwrap_or("0").to_owned();
        let effective_layer = decoded_name(if authored_layer == "0" {
            parent_layer
        } else {
            &authored_layer
        })
        .unwrap_or_else(|| authored_layer.clone());
        let inherited = if anchor_group(kind, f).and_then(|g| point(f,g).ok()).is_none() {
            attribute_subclass_anchor_fields(kind, f)
        } else { None };
        let anchor_fields = inherited.as_deref().unwrap_or(f);
        let group = anchor_group(kind, anchor_fields);
        let local = group.and_then(|g| point(anchor_fields, g).ok());
        // MTEXT insertion and DIMENSION group 10 definition point are WCS in
        // the containing drawing/block. The other authored points are OCS.
        let world = local
            .and_then(|p| {
                let located = if kind == "MTEXT" || (kind == "DIMENSION" && group == Some(10)) {
                    Ok(p)
                } else {
                    insertion_ocs(anchor_fields, p)
                };
                located.and_then(|p| parent.point(p)).ok()
            })
            .map(components);
        let text = (kind != "INSERT")
            .then(|| label_text(kind, raw, self.lines))
            .flatten();
        DxfLabelLocator {
            kind: kind.to_owned(),
            source: key(r, f),
            occurrence_path: path.to_vec(),
            authored_layer,
            effective_layer,
            block_name: (kind == "INSERT")
                .then(|| scalar(f, 2).ok().flatten().and_then(decoded_name))
                .flatten(),
            source_insert_array: None,
            display_text: text
                .as_ref()
                .map(|s| crate::model::dxf_display_text(s, kind == "MTEXT")),
            raw_text: text,
            text_encoding:None,
            attribute_tag: matches!(kind, "ATTRIB" | "ATTDEF")
                .then(|| scalar(f, 2).ok().flatten().and_then(decoded_name))
                .flatten(),
            attribute_binding,
            source_attribute_sequence_owner_basis:None,
            source_insertion_xyz: point(anchor_fields, 10).ok().map(components),
            source_alignment_xyz: point(anchor_fields, 11).ok().map(components),
            anchor_group: group,
            source_local_anchor_xyz: local.map(components),
            source_world_anchor_xyz: world,
            nominal_world_anchor_metres: world.zip(self.scale).and_then(|(p, s)| {
                let metric = p.map(|x| x * s);
                metric.iter().all(|x| x.is_finite()).then_some(metric)
            }),
            direction_evidence: label_direction(kind, f, anchor_fields, parent),
            dimension_evidence: (kind == "DIMENSION").then(|| dimension_direction(f,parent)),
            locator_state: if world.is_some() {
                "located_authored_insertion_alignment_or_definition_point"
            } else {
                "unlocated_source_point"
            },
            expansion_state: None,
        }
    }

    fn walk(
        &mut self,
        records: &[Record<'_, '_>],
        parent: Pose,
        parent_layer: &str,
        path: &[LabelSourceKey],
    ) -> P<()> {
        let mut index = 0;
        while let Some((r, raw)) = records.get(index).copied() {
            self.visited = self.visited.checked_add(1).ok_or(ExactDxfProfileError::Allocation("source visit count overflow"))?;
            self.expansion_mode.check_count("locator visited source records", self.visited)?;
            index += 1;
            let kind = r.value;
            if !matches!(
                kind,
                "INSERT" | "TEXT" | "MTEXT" | "ATTRIB" | "ATTDEF" | "DIMENSION"
            ) {
                continue;
            }
            let Ok(f) = entity_geometry_fields(raw) else {
                self.omissions += 1;
                continue;
            };
            if require_model_space(&f).is_err() {
                continue;
            }
            let binding = match kind {
                "ATTDEF" => Some("block_definition_template_not_instance_value"),
                "ATTRIB" => Some("unverified_attribute_owner"),
                _ => None,
            };
            let mut record = self.locator(r, raw, &f, parent, parent_layer, path, binding);
            if kind != "INSERT" {
                self.emit(record)?;
                continue;
            }
            let effective_layer = record.effective_layer.clone();
            let mut child_path = path.to_owned();
            child_path.push(record.source.clone());
            let flag = integer(&f, 66, Some(0));
            let sequence = matches!(flag, Ok(1))
                .then(|| source_audit::sequence_for_source(records,index-1,self.lines,self.block_record_handles).ok())
                .flatten();
            if matches!(flag, Ok(1)) && sequence.is_none() {
                record.attribute_binding = Some("unverified_attribute_sequence");
                self.omissions += 1;
            } else if sequence.is_some() {
                record.attribute_binding = Some("ordered_source_attribute_sequence");
            }
            // An attributed INSERT still carries source labels. This is
            // separate from the strict exact geometry import's admission rules.
            if sequence.as_ref().is_some_and(|(_,_,container)|*container) {
                record.source_attribute_sequence_owner_basis=Some("same_verified_block_record_owner");
            }
            let parsed_grid=insert_grid(&f);
            record.source_insert_array=parsed_grid.as_ref().ok().cloned().flatten();
            let mut placed = (|| -> R<(String,Option<crate::model::CadInsertArray>,Vec3,Vec3,Vec3,f64,Pose)> {
                let grid=parsed_grid?;
                if grid.is_some() && !matches!(flag,Ok(0)) {
                    return Err(invalid("attributed INSERT array requires verified cell bindings"));
                }
                if child_path.len() > 16 {return Err(invalid("unexpanded deep INSERT"));}
                let name=record.block_name.as_ref().ok_or(invalid("missing block name"))?.to_ascii_uppercase();
                let block=self.blocks.get(&name).ok_or(invalid("missing block definition"))?;
                if block.external||self.active.contains(&name){return Err(invalid("external or cyclic INSERT"));}
                let normal=oriented_normal(&f)?;
                let position=point(&f,10)?;
                let scale=Vec3::new(optional(&f,41,1.)?,optional(&f,42,1.)?,optional(&f,43,1.)?);
                let angle=optional(&f,50,0.)?;
                // Check the base placement before reporting that it is expanded.
                let base_pose=parent.compose(Pose::insert(normal,position,block.base,scale,angle)?)?;
                if let Some(grid)=&grid {
                    for cell in grid.corners().ok_or(invalid("invalid INSERT grid"))? {
                        let p=vector(grid.shifted_position(components(position),cell,angle).ok_or(invalid("INSERT array offset overflow or collapse"))?);
                        parent.compose(Pose::insert(normal,p,block.base,scale,angle)?)?;
                    }
                }
                Ok((name,grid,normal,position,scale,angle,base_pose))
            })();
            if let Ok((name,Some(grid),normal,position,scale,angle,_))=&placed {
                let block=&self.blocks[name];
                let records=grid.cell_count().and_then(|count|count.checked_mul(block.rows.len()))
                    .and_then(|x|x.checked_add(self.visited)).ok_or(ExactDxfProfileError::Allocation("INSERT array label record count overflow"))?;
                self.expansion_mode.check_count("expanded INSERT array label records",records)?;
                if block.rows.is_empty(){
                    placed=Err(invalid("empty reachable INSERT array definition"));
                }else if !grid.unique_positions(components(*position),*angle)||
                    !unique_grid_world(grid,*position,*normal,block.base,*scale,*angle,1.,parent).unwrap_or(false){
                    placed=Err(invalid("INSERT array cells collapse or allocation failed"));
                }
            }
            record.expansion_state=Some(match &placed{
                Ok((_,Some(_),..))=>"insert_array_occurrences_expanded",
                Ok(_)=>"ordinary_insert_occurrence_expanded",
                Err(_)=>{self.omissions+=1;"definition_expansion_unavailable"}
            });
            self.emit(record)?;
            if let Some((_, next, container)) = sequence {
                for (attr, a_raw) in records[index..next - 1].iter().copied() {
                    if let Ok(af) = entity_geometry_fields(a_raw) {
                        // ATTRIB is already authored in the containing space,
                        // not in the referenced block's definition coordinates.
                        let mut item = self.locator(
                            attr,
                            a_raw,
                            &af,
                            parent,
                            &effective_layer,
                            &child_path,
                            Some("ordered_source_attribute_sequence"),
                        );
                        if container {item.source_attribute_sequence_owner_basis=Some("same_verified_block_record_owner");}
                        self.emit(item)?;
                    }
                }
                index = next;
            }
            if let Ok((name,grid,normal,position,scale,angle,base_pose))=placed {
                let block=&self.blocks[&name];
                let count=grid.as_ref().and_then(|a|a.cell_count()).unwrap_or(1);
                self.active.insert(name.clone());
                if !block.rows.is_empty() {
                    for index in 0..count {
                        let cell=grid.as_ref().and_then(|a|a.cell(index));
                        let pose=if index==0{Ok(base_pose)}else{(||->R<Pose>{
                            let shifted=if let Some((grid,cell))=grid.as_ref().zip(cell){
                                vector(grid.shifted_position(components(position),cell,angle).ok_or(invalid("INSERT array offset overflow or collapse"))?)
                            }else{position};
                            parent.compose(Pose::insert(normal,shifted,block.base,scale,angle)?)
                        })()};
                        let Ok(pose)=pose else{self.omissions+=1;break;};
                        if let Some(last)=child_path.last_mut(){last.array_cell=cell;}
                        self.walk(&block.rows,pose,&effective_layer,&child_path)?;
                    }
                }
                self.active.remove(&name);
            }
        }
        Ok(())
    }
}

pub fn inspect_dxf_label_locators(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
) -> P<DxfLabelLocatorPage> {
    inspect_dxf_label_locators_local(&strict_dxf_text(input)?, policy, offset, limit)
}

pub fn inspect_dxf_label_locators_local(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
) -> P<DxfLabelLocatorPage> {
    if !(1..=256).contains(&limit) {
        return Err(ExactDxfProfileError::Limit);
    }
    collect_dxf_label_locators(source, policy, offset, limit)
}

/// Source-only label inspection with explicit local encoding evidence.
pub fn inspect_dxf_label_locators_evidence(
    source:&LocalDxfEvidence<'_>,policy:ExactDxfUnitPolicy,offset:usize,limit:usize,
)->P<DxfLabelLocatorPage>{
    if !(1..=256).contains(&limit) { return Err(ExactDxfProfileError::Limit); }
    let mut result=collect_dxf_label_locators_with_mode(source.source(),policy,offset,limit,ExpansionMode::Evidence)?;
    for row in &mut result.rows { source.mark(row); }
    Ok(result)
}
pub fn collect_all_dxf_label_locators_evidence(
    source:&LocalDxfEvidence<'_>,policy:ExactDxfUnitPolicy,
)->P<DxfLabelLocatorPage>{
    let mut result=collect_dxf_label_locators_with_mode(source.source(),policy,0,usize::MAX,ExpansionMode::Evidence)?;
    result.page_limit = result.eligible.max(1);
    for row in &mut result.rows { source.mark(row); }
    Ok(result)
}

/// Collect every admitted locator in one bounded native traversal, for a
/// trusted local page publisher. This does not widen the public page response.
pub fn collect_all_dxf_label_locators(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<DxfLabelLocatorPage> {
    collect_all_dxf_label_locators_local(&strict_dxf_text(input)?, policy)
}

pub fn collect_all_dxf_label_locators_local(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
) -> P<DxfLabelLocatorPage> {
    let result = collect_dxf_label_locators(source, policy, 0, CAP)?;
    if result.next_offset.is_some() {
        return Err(ExactDxfProfileError::Limit);
    }
    Ok(result)
}

fn collect_dxf_label_locators(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
) -> P<DxfLabelLocatorPage> {
    collect_dxf_label_locators_with_mode(source, policy, offset, limit, ExpansionMode::Strict)
}

fn collect_dxf_label_locators_with_mode(
    source: &LocalDxfText<'_>, policy: ExactDxfUnitPolicy, offset: usize, limit: usize,
    mode: ExpansionMode,
) -> P<DxfLabelLocatorPage> {
    let text = source.text();
    let lines = framed_source_lines(text)?;
    let pairs = profile_text_pairs_mode(text, mode)?;
    let sections = sections(&pairs)?;
    collect_dxf_label_locators_framed(policy, offset, limit, &sections, &lines, mode)
}

pub(super) fn collect_all_framed(
    policy: ExactDxfUnitPolicy,
    sections: &BTreeMap<&str, &[TextPair<'_>]>,
    lines: &[&str],
    mode: ExpansionMode,
) -> P<DxfLabelLocatorPage> {
    let limit = if mode.is_evidence() { usize::MAX } else { CAP };
    let mut result=collect_dxf_label_locators_framed(policy,0,limit,sections,lines,mode)?;
    if result.next_offset.is_some() { return Err(ExactDxfProfileError::Limit); }
    if limit == usize::MAX { result.page_limit = result.eligible.max(1); }
    Ok(result)
}

fn collect_dxf_label_locators_framed(
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
    sections: &BTreeMap<&str, &[TextPair<'_>]>,
    lines: &[&str],
    expansion_mode: ExpansionMode,
) -> P<DxfLabelLocatorPage> {
    let header = sections.get("HEADER").copied().unwrap_or_default();
    let source_insunits = document_insunits(header)?;
    let resolved_units = match resolve_document_units(source_insunits, policy) {
        Ok(unit) => Some(unit),
        Err(
            ExactDxfDocumentError::UnitsRequired | ExactDxfDocumentError::UnsupportedInsunits(_),
        ) if matches!(policy, ExactDxfUnitPolicy::RequireInsunits) => None,
        Err(e) => return Err(e.into()),
    };
    let scale = resolved_units.map(|u| u.to_meters_factor());
    // A raw source-unit placement needs no physical unit assumption.
    let row_limit = expansion_mode.source_record_limit();
    let blocks = block_map_limited(sections.get("BLOCKS").copied().unwrap_or_default(), 1., row_limit)?;
    let roots = records_limited(sections["ENTITIES"], row_limit)?;
    let owners=source_block_record_handles(sections.get("TABLES").copied().unwrap_or_default());
    let mut reader = LocatorReader {
        expansion_mode,
        blocks: &blocks,
        lines,
        block_record_handles:&owners,
        scale,
        offset,
        limit,
        visited: 0,
        eligible: 0,
        omissions: 0,
        active: BTreeSet::new(),
        page: Vec::new(),
    };
    reader.walk(&roots, Pose::identity(), "0", &[])?;
    let returned = reader.page.len();
    Ok(DxfLabelLocatorPage {
        schema: "tomo.dxf-label-locators/1",
        source_insunits,
        resolved_units,
        metres_per_source_unit: scale,
        coordinates: "raw_source_units_and_optional_nominal_metres",
        measurement_verified: false,
        model_space_only: true,
        omitted_or_unexpanded_branches: reader.omissions,
        page_offset: offset,
        page_limit: limit,
        eligible: reader.eligible,
        next_offset: (offset.saturating_add(returned) < reader.eligible)
            .then_some(offset + returned),
        rows: reader.page,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    // Author-created source with one shared definition, nonzero block base,
    // nested occurrences, ninety-degree placement and actual attribute chain.
    const DRAWING: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n5\n10\n2\nAXIS_LABEL\n8\n0\n10\n10\n20\n20\n30\n0\n\
0\nTEXT\n5\n11\n8\n0\n10\n1\n20\n2\n30\n0\n11\n12\n21\n23\n31\n0\n72\n1\n73\n2\n40\n1\n1\n A-1 \n\
0\nENDBLK\n5\n12\n0\nBLOCK\n5\n20\n2\nWRAPPER\n8\n0\n10\n0\n20\n0\n30\n0\n\
0\nINSERT\n5\n21\n8\n0\n2\nAXIS_LABEL\n10\n50\n20\n60\n30\n0\n\
0\nENDBLK\n5\n22\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
0\nINSERT\n5\n30\n8\nGRID\n2\nWRAPPER\n10\n100\n20\n200\n30\n0\n66\n1\n\
0\nATTRIB\n5\n31\n330\n30\n8\n0\n2\nAXIS\n1\nA2\n10\n1\n20\n2\n30\n0\n11\n101\n21\n201\n31\n0\n72\n1\n74\n2\n\
0\nSEQEND\n5\n32\n330\n30\n\
0\nINSERT\n5\n40\n8\nGRID\n2\nWRAPPER\n10\n300\n20\n400\n30\n0\n50\n90\n\
0\nMTEXT\n5\n50\n8\nGRID\n10\n9\n20\n8\n30\n0\n3\nplan \n1\nlabel\n\
0\nENDSEC\n0\nEOF\n";

    #[test]
    fn actual_nested_labels_and_attributes_are_located_without_geometry_import() {
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        let page = inspect_dxf_label_locators(DRAWING.as_bytes(), policy, 0, 256).unwrap();
        assert_eq!(page.eligible, 8);
        let text: Vec<_> = page.rows.iter().filter(|r| r.kind == "TEXT").collect();
        assert_eq!(text.len(), 2);
        assert_eq!(text[0].raw_text.as_deref(), Some(" A-1 "));
        assert_eq!(text[0].source_insertion_xyz, Some([1., 2., 0.]));
        assert_eq!(text[0].anchor_group, Some(11));
        assert_eq!(text[0].source_world_anchor_xyz, Some([152., 263., 0.]));
        assert_eq!(text[1].source_world_anchor_xyz, Some([237., 452., 0.]));
        assert_eq!(text[0].occurrence_path.len(), 2);
        assert_eq!(text[0].occurrence_path[0].handle.as_deref(), Some("30"));
        assert_eq!(text[1].occurrence_path[0].handle.as_deref(), Some("40"));
        assert_eq!(text[0].effective_layer, "GRID");
        let attribute = page.rows.iter().find(|r| r.kind == "ATTRIB").unwrap();
        assert_eq!(attribute.raw_text.as_deref(), Some("A2"));
        assert_eq!(attribute.attribute_tag.as_deref(), Some("AXIS"));
        assert_eq!(
            attribute.attribute_binding,
            Some("ordered_source_attribute_sequence")
        );
        assert_eq!(attribute.anchor_group, Some(11));
        assert_eq!(attribute.source_world_anchor_xyz, Some([101., 201., 0.]));
        assert_eq!(attribute.occurrence_path[0].handle.as_deref(), Some("30"));
        assert_eq!(
            page.rows.last().unwrap().raw_text.as_deref(),
            Some("plan label")
        );
        let first = inspect_dxf_label_locators(DRAWING.as_bytes(), policy, 0, 3).unwrap();
        let tail = inspect_dxf_label_locators(DRAWING.as_bytes(), policy, 3, 256).unwrap();
        assert_eq!(first.next_offset, Some(3));
        assert_eq!(tail.eligible, 8);
        assert_eq!(tail.rows.len(), 5);
        assert_eq!(tail.next_offset, None);
        if let Some(out) = std::env::var_os("TOMO_DXF_LABEL_FIXTURE_OUT") {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(out)
                .and_then(|mut f| f.write_all(DRAWING.as_bytes()))
                .unwrap();
        }
    }
    #[test]
    fn actual_mif_labels_decode_without_changing_raw_locator_evidence() {
        // Authored generic labels in documented MIF code pages 5 (CP936),
        // 1 (CP932), 2 (CP950), and 3 (CP949). Unknown/malformed stay raw.
        let raw = r"\M+5D6D0\M+5B9FA\M+182A0\M+2A4A4\M+3B0A1\M+5FFFF\M+4ABCD\M+5ZZZZ\U+2605";
        let drawing = DRAWING.replace(" A-1 ", raw);
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        let baseline = inspect_dxf_label_locators(DRAWING.as_bytes(), policy, 0, 256).unwrap();
        let page = inspect_dxf_label_locators(drawing.as_bytes(), policy, 0, 256).unwrap();
        assert_eq!(page.eligible, baseline.eligible);
        let expected = concat!("\u{4e2d}\u{56fd}\u{3042}\u{4e2d}\u{ac00}", r"\M+5FFFF\M+4ABCD\M+5ZZZZ", "\u{2605}");
        for (row, old) in page.rows.iter().zip(&baseline.rows) {
            if row.kind == "TEXT" {
                assert_eq!(row.raw_text.as_deref(), Some(raw));
                assert_eq!(row.display_text.as_deref(), Some(expected));
                assert_eq!(row.source_world_anchor_xyz, old.source_world_anchor_xyz);
                assert_eq!(row.occurrence_path.len(), old.occurrence_path.len());
                for (current, previous) in row.occurrence_path.iter().zip(&old.occurrence_path) {
                    assert_eq!(current.line, previous.line);
                    assert_eq!(current.handle, previous.handle);
                }
                assert_eq!(row.source.line, old.source.line);
                assert_eq!(row.source.handle, old.source.handle);
            }
        }
    }

    #[test]
    fn native_nested_label_and_dimension_directions_are_source_bound() {
        let drawing=DRAWING.replace("0\nENDBLK\n5\n12",concat!(
            "0\nDIMENSION\n5\n13\n8\n0\n70\n33\n10\n10\n20\n20\n30\n0\n13\n10\n23\n20\n33\n0\n14\n14\n24\n20\n34\n0\n",
            "0\nDIMENSION\n5\n14\n8\n0\n70\n32\n10\n10\n20\n20\n30\n0\n50\n90\n13\n10\n23\n20\n33\n0\n14\n14\n24\n20\n34\n0\n",
            "0\nMTEXT\n5\n15\n8\n0\n10\n10\n20\n20\n30\n0\n11\n1\n21\n0\n31\n0\n1\nlabel\n",
            "0\nENDBLK\n5\n12"
        )).replace("40\n1\n1\n A-1 ","40\n1\n50\n90\n1\n A-1 ");
        let page=inspect_dxf_label_locators(drawing.as_bytes(),ExactDxfUnitPolicy::RequireInsunits,0,256).unwrap();
        let find=|handle:&str, root:&str|page.rows.iter().find(|r|r.source.handle.as_deref()==Some(handle)&&r.occurrence_path.first().and_then(|p|p.handle.as_deref())==Some(root)).unwrap();
        let dim=find("13","30").dimension_evidence.as_ref().unwrap();
        assert_eq!(dim.world_dimension_line_direction,Some([1.,0.,0.]));
        assert_eq!(dim.world_extension_point_13,Some([150.,260.,0.]));
        assert_eq!(dim.world_extension_point_14,Some([154.,260.,0.]));
        assert!(!dim.measurement_verified);
        let dim=find("13","40").dimension_evidence.as_ref().unwrap();
        assert_eq!(dim.world_dimension_line_direction,Some([0.,1.,0.]));
        assert_eq!(dim.world_extension_point_13,Some([240.,450.,0.]));
        assert_eq!(dim.world_extension_point_14,Some([240.,454.,0.]));
        let rotated=find("14","40").dimension_evidence.as_ref().unwrap();
        assert_eq!(rotated.world_dimension_line_direction,Some([-1.,0.,0.]));
        assert_eq!(find("11","40").direction_evidence.as_ref().unwrap().world_text_or_baseline_direction,Some([-1.,0.,0.]));
        assert_eq!(find("15","40").direction_evidence.as_ref().unwrap().world_text_or_baseline_direction,Some([0.,1.,0.]));
    }
    #[test]
    fn attribute_subclass_repeated_default_does_not_hide_inherited_alignment() {
        let old = "0\nATTRIB\n5\n31\n330\n30\n8\n0\n2\nAXIS\n1\nA2\n10\n1\n20\n2\n30\n0\n11\n101\n21\n201\n31\n0\n72\n1\n74\n2\n";
        let new = "0\nATTRIB\n5\n31\n330\n30\n100\nAcDbEntity\n8\n0\n100\nAcDbText\n1\nA2\n10\n1\n20\n2\n30\n0\n11\n101\n21\n201\n31\n0\n72\n1\n100\nAcDbAttribute\n2\nAXIS\n74\n2\n72\n0\n11\n101\n21\n201\n31\n0\n";
        assert!(DRAWING.contains(old));
        let drawing = DRAWING.replace(old, new);
        let page=inspect_dxf_label_locators(drawing.as_bytes(),ExactDxfUnitPolicy::RequireInsunits,0,256).unwrap();
        let a=page.rows.iter().find(|r| r.kind=="ATTRIB").unwrap();
        assert_eq!(a.source_alignment_xyz,Some([101.,201.,0.]));
        assert_eq!(a.source_world_anchor_xyz,Some([101.,201.,0.]));
        assert_eq!(a.anchor_group,Some(11));
        assert_eq!(a.raw_text.as_deref(),Some("A2"));
        let conflicting=drawing.replace("72\n0\n11\n101", "72\n0\n11\n999");
        let page=inspect_dxf_label_locators(conflicting.as_bytes(),ExactDxfUnitPolicy::RequireInsunits,0,256).unwrap();
        let a=page.rows.iter().find(|r| r.kind=="ATTRIB").unwrap();
        assert_eq!(a.source_world_anchor_xyz,None);
        let f=vec![(100,"AcDbText".into()),(72,"5".into()),(11,"1".into()),(21,"2".into()),(31,"0".into()),
            (100,"AcDbAttributeDefinition".into()),(72,"0".into()),(11,"1".into()),(21,"2".into()),(31,"0".into())];
        let normalized=attribute_subclass_anchor_fields("ATTDEF",&f).unwrap();
        assert_eq!(anchor_group("ATTDEF",&normalized),Some(11));
        assert_eq!(components(point(&normalized,11).unwrap()),[1.,2.,0.]);
    }

}
