//! Explicit source-level diagnostics for a bounded exact curve DXF profile.
//! Never uses the legacy display tessellator.
use super::*;
#[path = "exact_dxf_attributed.rs"]
mod attributed;
#[path = "local_dxf_text.rs"]
mod local_text;
pub use local_text::{decode_local_dxf,decode_local_dxf_evidence,LocalDxfText,LocalDxfEvidence,DxfTextEncodingEvidence};
use local_text::strict_dxf_text;
#[path = "exact_dxf_affine.rs"]
mod dxfinsert;
#[path = "dxf_source_audit.rs"]
pub mod source_audit;
#[path = "dxf_label_locator.rs"]
pub mod label_locator;
use dxfinsert::AffineInsert as Pose;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
// Shared bounded native source-inspection capacity. The local paged carrier
// retains all rows; individual response/strict checkpoint limits are separate.
const CAP: usize = 400_000;
pub const MAX_EXACT_DXF_SOURCE_BYTES: usize = 96 * 1024 * 1024;
const BYTES: usize = MAX_EXACT_DXF_SOURCE_BYTES;
const MAX_PROFILE_GROUPS: usize = CAP * 16;
// Local evidence inspection has no fixed source record/curve/group budget.
// Native editing retains the original limits. Both paths validate actual
// geometry, nesting, input framing and allocation failures.
#[derive(Clone, Copy)]
enum ExpansionMode {
    Strict,
    Evidence,
}

impl ExpansionMode {
    fn source_record_limit(self) -> usize {
        match self { Self::Strict => CAP, Self::Evidence => usize::MAX }
    }
    fn is_evidence(self) -> bool {
        matches!(self, Self::Evidence)
    }
    fn check_count(self, stage: &'static str, count: usize) -> P<()> {
        if !self.is_evidence() && count > CAP {
            return Err(ExactDxfProfileError::ExpansionLimit { stage, count, limit: CAP, unit: "records_or_curves" });
        }
        Ok(())
    }
}

fn reserve_profile<T>(v: &mut Vec<T>, additional: usize, stage: &'static str) -> P<()> {
    v.try_reserve(additional).map_err(|_| ExactDxfProfileError::Allocation(stage))
}

fn framed_source_lines(text: &str) -> P<Vec<&str>> {
    let mut lines = Vec::new();
    for line in text.lines() {
        reserve_profile(&mut lines, 1, "source line index")?;
        lines.push(line);
    }
    Ok(lines)
}

#[derive(Debug, thiserror::Error)]
pub enum ExactDxfProfileError {
    #[error(transparent)]
    Document(#[from] ExactDxfDocumentError),
    #[error("DXF encoding is not certified")]
    Encoding,
    #[error("DXF profile exceeds record or byte budget")]
    Limit,
    #[error("DXF profile exceeds record or byte budget: {stage} ({count} > {limit} {unit})")]
    ExpansionLimit { stage: &'static str, count: usize, limit: usize, unit: &'static str },
    #[error("DXF source allocation failed at {0}")]
    Allocation(&'static str),
    #[error("strict exact DXF profile omitted {0} reachable source records")]
    Incomplete(usize),
}
type P<T> = Result<T, ExactDxfProfileError>;

// Enforce the existing index budget during framing, rather than growing the
// entire group-pair table for a packed/malformed input before checking it.
fn profile_text_pairs(text: &str) -> P<Vec<TextPair<'_>>> {
    profile_text_pairs_mode(text, ExpansionMode::Strict)
}
fn profile_text_pairs_mode(text: &str, mode: ExpansionMode) -> P<Vec<TextPair<'_>>> {
    let limit = if mode.is_evidence() { usize::MAX } else { MAX_PROFILE_GROUPS };
    exact_text_pairs_bounded(text, limit).map_err(|error| match error {
        ExactDxfDocumentError::GroupBudget { limit } => ExactDxfProfileError::ExpansionLimit { stage: "source group framing", count: limit.saturating_add(1), limit, unit: "groups" },
        other => other.into(),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceDisposition {
    pub ordinal: usize,
    pub line: usize,
    pub kind: String,
    pub handle: Option<String>,
    pub layer: String,
    pub occurrence_path: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub array_cells: Vec<ArraySourceCell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_insert_array: Option<crate::model::CadInsertArray>,
    pub accepted_segments: usize,
    pub disposition: String,
    pub reason: Option<String>,
    /// Authored group 42 on an open LWPOLYLINE's last vertex: no following segment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unused_open_terminal_bulge: Option<f64>,
    /// Authored closed flag retraces a finite straight span. Read-only
    /// geometry retains one support line, never a closed region or fill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_only_retraced_span: Option<bool>,
    /// Source-only view of a width-bearing stroke; never an imported boundary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wide_polyline_evidence: Option<WidePolylineSourceEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wide_polyline_evidence_unavailable: Option<String>,
    /// Source-inspection only: ordinary attributed occurrence expanded after
    /// the ordered source attribute binding was actually validated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_only_attributed_occurrence_expanded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_attribute_sequence_owner_basis: Option<&'static str>,
    /// Native source outline of a 2D filled SOLID entity, never a 3D BRep.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solid_fill_evidence: Option<SolidFillSourceEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solid_fill_evidence_unavailable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_outline_evidence: Option<FaceOutlineSourceEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_outline_evidence_unavailable: Option<String>,
    /// Read-only legacy POLYLINE parent/physical child sequence, distinct from
    /// strict imports and construction boundary inference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_polyline_evidence: Option<LegacyPolylineSourceEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_polyline_evidence_unavailable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hatch_line_loop_evidence: Option<Vec<HatchLineLoopSourceEvidence>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hatch_line_loop_evidence_unavailable: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ArraySourceCell {
    pub insert_ordinal: usize,
    pub cell: crate::model::CadInsertCell,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExactDxfProfileCurve {
    pub source_record: usize,
    pub segment: usize,
    /// For HATCH only: (zero-based boundary path, original group 92 flags).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boundary: Option<(usize, usize)>,
    pub curve: Curve3D,
    pub domain: ParameterRange,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceOcsToWorld {
    pub origin_metres: [f64;3],
    pub x_axis_metres_per_source_unit: [f64;3],
    pub y_axis_metres_per_source_unit: [f64;3],
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidePolylineSourceEvidence {
    pub raw_source: RawWidePolyline,
    pub source_ocs_to_world: SourceOcsToWorld,
    pub world_centerline_metres: Vec<ExactDxfProfileCurve>,
    pub unused_open_terminal_bulge: Option<f64>,
    pub boundary_geometry_verified: bool,
    pub world_width_verified: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SolidFillSourceEvidence {
    /// Original groups 10, 11, 12, 13, in the DXF's authored OCS.
    pub source_corner_xyz:[ [f64;3]; 4],
    pub source_normal:[f64;3],
    pub source_thickness:f64,
    /// DXF SOLID's third point is opposite the second, so a quadrilateral
    /// perimeter follows groups 10, 11, 13, 12. The triangle repeats 12 at 13.
    pub outline_corner_groups:Vec<i32>,
    pub world_outline_metres:Vec<[f64;3]>,
    pub outline_segments:Vec<ExactDxfProfileCurve>,
    pub building_component_boundary_verified:bool,
    pub solid_3d_verified:bool,
}
/// DXF 3DFACE corners are WCS in the containing source/block; unlike
/// SOLID they are already in cyclic order. Preserve edge flags and actual
/// lines, without importing a surface or certifying a building component.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FaceOutlineSourceEvidence {
    pub source_corner_xyz: [[f64; 3]; 4],
    pub source_invisible_edge_flags: usize,
    pub source_triangle_fourth_corner_repeated: bool,
    pub world_outline_metres: Vec<[f64; 3]>,
    pub outline_segments: Vec<ExactDxfProfileCurve>,
    pub outline_segment_source_edge_indices: Vec<usize>,
    pub outline_segment_invisible: Vec<bool>,
    pub source_planar_convex_outline_candidate: bool,
    pub building_component_boundary_verified: bool,
    pub solid_3d_verified: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LegacyPolylineVertexEvidence {
    pub source_line:usize,
    pub source_handle:Option<String>,
    pub source_xyz:[f64;3],
    pub vertex_flags:usize,
    pub source_start_width:Option<f64>,
    pub source_end_width:Option<f64>,
    pub source_bulge:Option<f64>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LegacyPolylineSourceEvidence {
    pub polyline_flags:usize,
    pub coordinate_basis:&'static str,
    pub authored_closed:bool,
    pub source_elevation:f64,
    pub source_default_start_width:Option<f64>,
    pub source_default_end_width:Option<f64>,
    pub source_normal:[f64;3],
    pub source_vertices:Vec<LegacyPolylineVertexEvidence>,
    pub source_seqend_line:usize,
    pub source_seqend_handle:Option<String>,
    pub source_seqend_owner_basis:&'static str,
    pub world_centerline_metres:Vec<ExactDxfProfileCurve>,
    pub unused_open_terminal_bulge:Option<f64>,
    pub building_component_boundary_verified:bool,
    pub solid_3d_verified:bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HatchLineLoopSourceEvidence {
    pub source_boundary_flags:usize,
    pub raw_edges:Vec<RawHatchLineEdge>,
    pub zero_length_edge_count:usize,
    /// Consecutive nondegenerate line end -> next start, in raw source units.
    pub source_gap_lengths:Vec<f64>,
    pub max_source_gap:f64,
    pub max_world_gap_metres:f64,
    pub nominal_start_vertex_signed_area_source_units2:f64,
    pub closed_exact_source_ring:bool,
    /// Advisory only, never repaired. A caller can compare the actual maxima
    /// with its own project tolerance rather than use this default.
    pub nominal_candidate_source_tolerance:f64,
    pub nominal_candidate_world_tolerance_metres:f64,
    pub nominal_closed_candidate:bool,
    pub world_line_edges:Vec<ExactDxfProfileCurve>,
    pub fill_boundary_verified:bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExactDxfProfileReport {
    pub source_insunits: Option<i32>,
    pub resolved_units: crate::model::CadUnits,
    pub metres_per_source_unit: f64,
    pub source_records: Vec<SourceDisposition>,
    pub curves: Vec<ExactDxfProfileCurve>,
    pub unreferenced_blocks: Vec<String>,
    pub complete: bool,
}
/// A block definition that the exact profile did not traverse. Include its
/// physical rows without inferring a placement or copying raw attributes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExactDxfExcludedBlock {
    pub block: String,
    pub reason: &'static str,
    pub records: Vec<ExactDxfExcludedBlockRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExactDxfExcludedBlockRecord {
    pub line: usize,
    pub kind: String,
    pub handle: Option<String>,
}

fn decoded_name(raw: &str) -> Option<String> {
    let decoded = crate::model::dxf_unicode_name(raw);
    (!decoded.is_empty() && !decoded.contains("\\U+")).then_some(decoded)
}
fn invalid(reason: &'static str) -> ExactCurveError {
    ExactCurveError::Unsupported(reason)
}
/// Parse the common DXF INSERT grid tags once for display and exact readers.
/// Missing counts are one; an authored zero or negative count is not a grid.
pub(crate) fn insert_grid(f:&[Field])->R<Option<crate::model::CadInsertArray>> {
    let columns=u32::try_from(integer(f,70,Some(1))?).map_err(|_|invalid("INSERT column count overflow"))?;
    let rows=u32::try_from(integer(f,71,Some(1))?).map_err(|_|invalid("INSERT row count overflow"))?;
    if columns==0||rows==0{return Err(invalid("invalid INSERT array count"));}
    if columns==1&&rows==1{return Ok(None);}
    let grid=crate::model::CadInsertArray {
        columns, rows,
        column_spacing:if columns>1{optional(f,44,0.)?}else{optional(f,44,0.).unwrap_or(0.)},
        row_spacing:if rows>1{optional(f,45,0.)?}else{optional(f,45,0.).unwrap_or(0.)},
    };
    grid.cell_count().ok_or(invalid("invalid INSERT array"))?;
    Ok(Some(grid))
}
/// The exact-geometry and label carriers use their existing composed placement
/// to verify only precision-risk array origins before any child publication.
fn unique_grid_world(grid:&crate::model::CadInsertArray,position:Vec3,normal:Vec3,
    block_base:Vec3,scale:Vec3,angle:f64,unit:f64,parent:Pose)->R<bool>{
    use crate::model::CadInsertCell;
    let ocs=Pose::insert(normal,Vec3::zero(),Vec3::zero(),Vec3::new(1.,1.,1.),0.)?;
    let step=|cell|->R<[f64;3]>{
        let offset=vector(grid.rotated_offset(cell,angle).ok_or(invalid("INSERT array offset overflow"))?);
        Ok(components(parent.direction(ocs.direction(offset*unit))))
    };
    let (rows,columns)=grid.counts().ok_or(invalid("invalid INSERT grid"))?;
    let col=if columns>1{step(CadInsertCell{row:0,column:1})?}else{[0.;3]};
    let row=if rows>1{step(CadInsertCell{row:1,column:0})?}else{[0.;3]};
    Ok(grid.unique_mapped_positions(col,row,|cell|{
        let shifted=vector(grid.shifted_position(components(position),cell,angle)?);
        let pose=parent.compose(Pose::insert(normal,metric_point(shifted,unit).ok()?,block_base,scale,angle).ok()?).ok()?;
        pose.point(block_base).ok().map(components)
    }))
}
fn optional(f: &[Field], code: i32, default: f64) -> R<f64> {
    scalar(f, code)?
        .map(|s| number(s, code))
        .transpose()
        .map(|v| v.unwrap_or(default))
}
fn point(f: &[Field], code: i32) -> R<Vec3> {
    Ok(Vec3::new(
        real(f, code)?,
        real(f, code + 10)?,
        optional(f, code + 20, 0.)?,
    ))
}
fn line(a: Vec3, b: Vec3) -> R<ExactDxfCurve> {
    if a == b {
        return Err(ExactCurveError::InvalidGeometry(
            "zero-length line or conversion collapse",
        ));
    }
    Ok(ExactDxfCurve {
        curve: Curve3D::Line { start: a, end: b },
        domain: ParameterRange { min: 0., max: 1. },
    })
}
type Record<'a, 'b> = (&'a TextPair<'b>, &'a [TextPair<'b>]);
fn records<'a, 'b>(rows: &'a [TextPair<'b>]) -> P<Vec<Record<'a, 'b>>> {
    records_limited(rows, CAP)
}
fn records_limited<'a, 'b>(rows: &'a [TextPair<'b>], limit: usize) -> P<Vec<Record<'a, 'b>>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(r) = rows.get(pos) {
        if r.code != 0 || r.value.is_empty() {
            return Err(syntax(r.line, "expected record marker").into());
        }
        let end = rows[pos + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(rows.len(), |i| pos + 1 + i);
        reserve_profile(&mut out, 1, "physical source record index")?;
        out.push((r, &rows[pos + 1..end]));
        pos = end;
        if out.len() > limit {
            return Err(ExactDxfProfileError::ExpansionLimit { stage: "physical source records", count: out.len(), limit, unit: "records" });
        }
    }
    Ok(out)
}
fn sections<'a, 'b>(pairs: &'a [TextPair<'b>]) -> P<BTreeMap<&'b str, &'a [TextPair<'b>]>> {
    exact_sections(pairs)?;
    let mut result = BTreeMap::new();
    let mut i = 0;
    while i < pairs.len() && !section_marker(&pairs[i], "EOF") {
        let name = &pairs[i + 1];
        let start = i + 2;
        let end = pairs[start..]
            .iter()
            .position(|p| section_marker(p, "ENDSEC"))
            .map(|n| n + start)
            .ok_or_else(|| syntax(name.line, "missing section terminator"))?;
        if result.insert(name.value, &pairs[start..end]).is_some() {
            return Err(syntax(name.line, "duplicate section").into());
        }
        i = end + 1;
    }
    Ok(result)
}
struct Block<'a, 'b> {
    base: Vec3,
    owner: Option<String>,
    external: bool,
    rows: Vec<Record<'a, 'b>>,
}
fn block_map_limited<'a, 'b>(rows: &'a [TextPair<'b>], scale: f64, limit: usize) -> P<BTreeMap<String, Block<'a, 'b>>> {
    let mut result = BTreeMap::new();
    let mut active: Option<(String, Block<'a, 'b>)> = None;
    for (r, raw) in records_limited(rows, limit)? {
        match r.value {
            "BLOCK" => {
                if active.is_some() {
                    return Err(syntax(r.line, "nested BLOCK declaration").into());
                }
                let f = entity_geometry_fields(raw)
                    .map_err(|_| syntax(r.line, "invalid block header"))?;
                let name = scalar(&f, 2)
                    .map_err(|_| syntax(r.line, "invalid block name"))?
                    .and_then(decoded_name)
                    .ok_or_else(|| syntax(r.line, "missing or invalid block name"))?
                    .to_ascii_uppercase();
                let base = metric_point(
                    point(&f, 10).map_err(|_| syntax(r.line, "invalid block base"))?,
                    scale,
                )
                .map_err(|_| syntax(r.line, "invalid block metric base"))?;
                let flags =
                    integer(&f, 70, Some(0)).map_err(|_| syntax(r.line, "invalid block flags"))?;
                let external = flags & !3 != 0
                    || scalar(&f, 1)
                        .map_err(|_| syntax(r.line, "invalid block reference path"))?
                        .is_some_and(|s| !s.is_empty());
                active = Some((
                    name,
                    Block {
                        base,
                        owner: scalar(&f, 330).ok().flatten().map(str::to_owned),
                        external,
                        rows: vec![],
                    },
                ));
            }
            "ENDBLK" => {
                let (name, b) = active
                    .take()
                    .ok_or_else(|| syntax(r.line, "orphan ENDBLK"))?;
                if result.insert(name, b).is_some() {
                    return Err(syntax(r.line, "duplicate block name").into());
                }
            }
            _ => {
                let rows = &mut active.as_mut().ok_or_else(|| syntax(r.line, "record outside block"))?.1.rows;
                reserve_profile(rows, 1, "block definition records")?;
                rows.push((r, raw));
            }
        }
    }
    if active.is_some() {
        return Err(syntax(1, "missing ENDBLK").into());
    }
    Ok(result)
}
struct Reader<'a, 'b> {
    scale: f64,
    blocks: &'a BTreeMap<String, Block<'a, 'b>>,
    layers: BTreeSet<String>,
    active: BTreeSet<String>,
    used: BTreeSet<String>,
    report: ExactDxfProfileReport,
    expansion_mode: ExpansionMode,
    array_cells: Vec<ArraySourceCell>,
}
fn solid_fill_source_evidence(f:&[Field],scale:f64,parent:Pose,source_record:usize)->R<SolidFillSourceEvidence>{
    let raw=[point(f,10)?,point(f,11)?,point(f,12)?,point(f,13)?];
    if raw.iter().any(|p|p.z!=raw[0].z) {
        return Err(invalid("SOLID corners are not a common OCS plane"));
    }
    let order=if raw[2]==raw[3] {vec![0,1,2]} else {vec![0,1,3,2]};
    let v:Vec<_>=order.iter().map(|&i|raw[i]).collect();
    // A simple nonzero-area 2D perimeter only. Do not infer a polygon
    // when a filled primitive's authored vertices cross or touch themselves.
    for (i,a) in v.iter().enumerate() {
        if v[..i].contains(a) {return Err(invalid("SOLID outline repeats a corner"));}
    }
    fn orient(a:Vec3,b:Vec3,c:Vec3)->f64 {(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x)}
    fn on(a:Vec3,b:Vec3,c:Vec3)->bool {
        c.x>=a.x.min(b.x) && c.x<=a.x.max(b.x) && c.y>=a.y.min(b.y) && c.y<=a.y.max(b.y)
    }
    fn intersects(a:Vec3,b:Vec3,c:Vec3,d:Vec3)->bool{
        let (u,v,w,z)=(orient(a,b,c),orient(a,b,d),orient(c,d,a),orient(c,d,b));
        (u==0. && on(a,b,c)) || (v==0. && on(a,b,d)) || (w==0. && on(c,d,a)) || (z==0. && on(c,d,b))
            || (u.signum()!=v.signum() && w.signum()!=z.signum() && u!=0. && v!=0. && w!=0. && z!=0.)
    }
    let area_twice=(1..v.len()-1).map(|i|orient(v[0],v[i],v[i+1])).sum::<f64>();
    if !area_twice.is_finite() || area_twice==0. {
        return Err(invalid("degenerate SOLID source outline"));
    }
    if v.len()==4 && (intersects(v[0],v[1],v[2],v[3]) || intersects(v[1],v[2],v[3],v[0])) {
        return Err(invalid("self-intersecting SOLID source outline"));
    }
    let normal=oriented_normal(f)?;
    let x_axis=vector(tomo_dxf_arc::ocs::ocs_x(components(normal)));
    let y_axis=normal.cross(x_axis);
    let ocs_point=|p:Vec3|->R<Vec3>{
        Ok(x_axis*metric(p.x,scale)?+y_axis*metric(p.y,scale)?+normal*metric(p.z,scale)?)
    };
    let local=v.into_iter().map(ocs_point).collect::<R<Vec<_>>>()?;
    let world_outline_metres=local.iter().map(|p|parent.point(*p).map(components)).collect::<R<Vec<_>>>()?;
    let outline_segments=(0..local.len()).map(|segment|{
        let c=parent.curve(line(local[segment],local[(segment+1)%local.len()])?)?;
        Ok(ExactDxfProfileCurve{source_record,segment,boundary:None,curve:c.curve,domain:c.domain})
    }).collect::<R<Vec<_>>>()?;
    Ok(SolidFillSourceEvidence{
        source_corner_xyz:raw.map(components),
        source_normal:[optional(f,210,0.)?,optional(f,220,0.)?,optional(f,230,1.)?],
        source_thickness:optional(f,39,0.)?,
        outline_corner_groups:order.into_iter().map(|i|10+i as i32).collect(),
        world_outline_metres,outline_segments,
        building_component_boundary_verified:false,solid_3d_verified:false,
    })
}
fn face_outline_source_evidence(f:&[Field],scale:f64,parent:Pose,source_record:usize)->R<FaceOutlineSourceEvidence>{
    // Autodesk DXF 3DFACE groups 10..13: WCS corners in cyclic order;
    // fourth repeats third only for a triangle. Group 70 bit i hides edge i.
    let raw=[point(f,10)?,point(f,11)?,point(f,12)?,point(f,13)?];
    let flags=integer(f,70,Some(0))?;
    let triangle=raw[2]==raw[3];
    let corners=if triangle {&raw[..3]} else {&raw[..]};
    let normal=(raw[1]-raw[0]).cross(raw[2]-raw[0]);
    let planar=vector_length(normal)>0. && corners.iter().all(|p|normal.dot(*p-raw[0])==0.);
    let convex=planar && (0..corners.len()).all(|i|{
        let a=corners[i];
        let b=corners[(i+1)%corners.len()];
        let c=corners[(i+2)%corners.len()];
        let turn=(b-a).cross(c-b).dot(normal);
        turn.is_finite() && turn>0.
    });
    let local=raw.iter().map(|p|Ok(Vec3::new(metric(p.x,scale)?,metric(p.y,scale)?,metric(p.z,scale)?)))
        .collect::<R<Vec<_>>>()?;
    let world_outline_metres=local[..corners.len()].iter()
        .map(|p|parent.point(*p).map(components)).collect::<R<Vec<_>>>()?;
    let mut outline_segments=Vec::new();
    let mut outline_segment_source_edge_indices=Vec::new();
    let mut outline_segment_invisible=Vec::new();
    for edge in 0..4 {
        // A repeated source vertex is not a line. In the triangle case the
        // closing edge still corresponds to the fourth authored flag.
        let next=(edge+1)%4;
        if raw[edge]==raw[next] {continue;}
        let c=parent.curve(line(local[edge],local[next])?)?;
        outline_segments.push(ExactDxfProfileCurve{source_record,segment:edge,boundary:None,curve:c.curve,domain:c.domain});
        outline_segment_source_edge_indices.push(edge);
        outline_segment_invisible.push(flags & (1<<edge)!=0);
    }
    Ok(FaceOutlineSourceEvidence{
        source_corner_xyz:raw.map(components),source_invisible_edge_flags:flags,
        source_triangle_fourth_corner_repeated:triangle,world_outline_metres,outline_segments,
        outline_segment_source_edge_indices,outline_segment_invisible,
        source_planar_convex_outline_candidate:convex,
        building_component_boundary_verified:false,solid_3d_verified:false,
    })
}
fn legacy_polyline_source_evidence(
    rows:&[Record<'_, '_>], start:usize, scale:f64,parent:Pose,source_record:usize,
    block_record_handles:&BTreeSet<String>,
)->R<LegacyPolylineSourceEvidence>{
    let (p,raw)=rows[start];
    let f=entity_geometry_fields(raw)?;
    let flags=integer(&f,70,Some(0))?;
    let is_3d=flags&8!=0;
    let allowed=if is_3d {137} else {129};
    if flags & !allowed != 0 || integer(&f,75,Some(0))?!=0 {
        return Err(invalid("legacy POLYLINE fitted or mesh path is not an ordinary curve"));
    }
    let closed=flags&1!=0;
    let canonical=|fields:&[Field],code:i32,ln:usize|->R<Option<String>>{
        scalar(fields,code)?.map(|v|source_audit::canonical_handle(v,ln)
            .map_err(|_|invalid("invalid legacy POLYLINE sequence handle"))).transpose()
    };
    let handle=canonical(&f,5,p.line)?;
    let container=canonical(&f,330,p.line)?;
    let owner_basis=|fields:&[Field],ln:usize|->R<&'static str>{
        let owner=canonical(fields,330,ln)?;
        match owner {
            None=>Ok("unspecified_owner_physical_sequence"),
            Some(o) if handle.as_ref()==Some(&o)=>Ok("polyline_owner"),
            Some(o) if container.as_ref()==Some(&o) && block_record_handles.contains(&o)=>Ok("same_verified_block_record_owner"),
            _=>Err(invalid("legacy POLYLINE child owner contradicts physical sequence")),
        }
    };
    fn opt_width(f:&[Field],code:i32)->R<Option<f64>>{
        let v=scalar(f,code)?.map(|s|number(s,code)).transpose()?;
        if v.is_some_and(|x|x<0.) {return Err(ExactCurveError::InvalidGroup(code));}
        Ok(v)
    }
    let default_start=opt_width(&f,40)?;
    let default_end=opt_width(&f,41)?;
    let mut vertices=Vec::new();let mut i=start+1;
    while let Some((v,raw))=rows.get(i).copied(){
        if v.value!="VERTEX"{break;}
        let vf=entity_geometry_fields(raw)?;
        require_model_space(&vf)?;
        owner_basis(&vf,v.line)?;
        let vflags=integer(&vf,70,Some(0))?;
        if vflags!=if is_3d {32}else{0} {
            return Err(invalid("legacy POLYLINE vertex flags do not describe ordinary curve"));
        }
        vertices.push(LegacyPolylineVertexEvidence{
            source_line:v.line,source_handle:scalar(&vf,5)?.map(str::to_owned),source_xyz:components(point(&vf,10)?),
            vertex_flags:vflags,source_start_width:opt_width(&vf,40)?,source_end_width:opt_width(&vf,41)?,
            source_bulge:scalar(&vf,42)?.map(|s|number(s,42)).transpose()?,
        });
        i+=1;
    }
    let (end,eraw)=rows.get(i).copied().ok_or(invalid("missing legacy POLYLINE SEQEND"))?;
    if end.value!="SEQEND" || vertices.len()<2 {return Err(invalid("legacy POLYLINE missing vertices or SEQEND"));}
    let ef=entity_geometry_fields(eraw)?; require_model_space(&ef)?;
    let source_seqend_owner_basis=owner_basis(&ef,end.line)?;
    let (curves,unused_open_terminal_bulge)=if is_3d{
        if vertices.iter().any(|v|v.source_bulge.unwrap_or(0.)!=0.) {
            return Err(invalid("3D POLYLINE bulge has no verified planar arc"));
        }
        let mut points=vertices.iter().map(|v|metric_point(vector(v.source_xyz),scale)).collect::<R<Vec<_>>>()?;
        points.dedup();
        if closed && points.len()>2 && points.first()==points.last(){points.pop();}
        if points.len()<2 || (closed && points.len()<3){return Err(invalid("degenerate legacy 3D POLYLINE"));}
        let curves=(0..points.len()-usize::from(!closed)).map(|i|line(points[i],points[(i+1)%points.len()])).collect::<R<Vec<_>>>()?;
        (curves,None)
    } else {
        let raw=vertices.iter().map(|v|(v.source_xyz,v.source_bulge.unwrap_or(0.))).collect::<Vec<_>>();
        let path=super::paths::legacy_2d_path(&f,&raw,scale,closed)?;
        (path.segments,path.unused_open_terminal_bulge)
    };
    let world_centerline_metres=curves.into_iter().enumerate().map(|(segment,c)|{
        let c=parent.curve(c)?;
        Ok(ExactDxfProfileCurve{source_record,segment,boundary:None,curve:c.curve,domain:c.domain})
    }).collect::<R<Vec<_>>>()?;
    Ok(LegacyPolylineSourceEvidence{
        polyline_flags:flags,coordinate_basis:if is_3d{"wcs_in_containing_space"}else{"ocs_in_containing_space"},
        authored_closed:closed,source_elevation:optional(&f,30,0.)?,source_default_start_width:default_start,source_default_end_width:default_end,
        source_normal:[optional(&f,210,0.)?,optional(&f,220,0.)?,optional(&f,230,1.)?],
        source_vertices:vertices,source_seqend_line:end.line,source_seqend_handle:scalar(&ef,5)?.map(str::to_owned),source_seqend_owner_basis,
        world_centerline_metres,unused_open_terminal_bulge,building_component_boundary_verified:false,solid_3d_verified:false,
    })
}
fn hatch_line_loop_source_evidence(f:&[Field],scale:f64,parent:Pose,source_record:usize)->R<Vec<HatchLineLoopSourceEvidence>>{
    super::paths::hatch_line_source_paths(f,scale)?.into_iter().enumerate().map(|(index,p)|{
        let world_line_edges=p.segments.into_iter().enumerate().map(|(segment,c)|{
            let c=parent.curve(c)?;
            Ok(ExactDxfProfileCurve{source_record,segment,boundary:Some((index,p.flags)),curve:c.curve,domain:c.domain})
        }).collect::<R<Vec<_>>>()?;
        let max_source_gap=p.source_gap_lengths.iter().copied().fold(0.,f64::max);
        let mut max_world_gap_metres=0f64;
        for (a,b) in world_line_edges.iter().zip(world_line_edges.iter().cycle().skip(1)){
            let (Curve3D::Line{end,..},Curve3D::Line{start,..})=(&a.curve,&b.curve) else {
                return Err(invalid("non-line transformed HATCH edge"));
            };
            max_world_gap_metres=max_world_gap_metres.max(vector_length(*end-*start));
        }
        let area_nonzero=world_line_edges.len()>=3 && p.nominal_start_vertex_signed_area_source_units2!=0.;
        let source_tolerance=1e-6;
        let world_tolerance=1e-9;
        let closed_exact_source_ring=area_nonzero && max_source_gap==0.;
        let nominal_closed_candidate=area_nonzero && max_source_gap<=source_tolerance && max_world_gap_metres<=world_tolerance;
        Ok(HatchLineLoopSourceEvidence{
            source_boundary_flags:p.flags,raw_edges:p.raw_edges,zero_length_edge_count:p.zero_length_edge_count,
            source_gap_lengths:p.source_gap_lengths,max_source_gap,max_world_gap_metres,
            nominal_start_vertex_signed_area_source_units2:p.nominal_start_vertex_signed_area_source_units2,
            closed_exact_source_ring,nominal_candidate_source_tolerance:source_tolerance,
            nominal_candidate_world_tolerance_metres:world_tolerance,nominal_closed_candidate,
            world_line_edges,fill_boundary_verified:false,
        })
    }).collect()
}
fn source_block_record_handles(rows:&[TextPair<'_>])->BTreeSet<String>{
    // Only actual, unique BLOCK_RECORD table handles qualify; an unreadable
    // table supplies no permission to admit an alternate owner.
    attributed::block_record_owners(rows).map(|m|m.into_values().collect()).unwrap_or_default()
}
impl Reader<'_, '_> {
    fn omit(&mut self, i: usize, reason: impl ToString) {
        self.report.complete = false;
        self.report.source_records[i].disposition = "omitted".into();
        self.report.source_records[i].reason = Some(reason.to_string());
    }
    fn visit(
        &mut self,
        row: Record<'_, '_>,
        parent: Pose,
        parent_layer: &str,
        path: &[usize],
    ) -> P<()> {
        self.visit_source_occurrence(row,parent,parent_layer,path,None,None)
    }

    fn visit_rows(
        &mut self, rows:&[Record<'_, '_>], parent:Pose, parent_layer:&str,
        path:&[usize], source_lines:Option<(&[&str],&BTreeSet<String>)>,
    ) -> P<()> {
        for (index,&row) in rows.iter().enumerate() {
            // A physical, consecutive ATTRIB/SEQEND binding is already
            // validated by the native source audit. The same proof is valid
            // within a reachable ordinary block definition, not just roots.
            let sequence_basis=source_lines.and_then(|(lines,owners)| {
                if row.0.value!="INSERT" || !entity_geometry_fields(row.1).ok().is_some_and(|f|matches!(integer(&f,66,Some(0)),Ok(1))) {return None;}
                source_audit::sequence_for_source(rows,index,lines,owners).ok()
                    .map(|(_,_,container)|if container {"same_verified_block_record_owner"} else {"insert_or_unspecified_seqend_owner"})
            });
            let before=self.report.source_records.len();
            self.visit_source_occurrence(row,parent,parent_layer,path,source_lines,sequence_basis)?;
            if row.0.value=="POLYLINE" && source_lines.is_some() &&
                self.report.source_records[before].reason.as_deref().is_some_and(|e|e.contains("unsupported source entity in precise curve profile")) {
                let (_,owners)=source_lines.expect("source mode");
                match legacy_polyline_source_evidence(rows,index,self.scale,parent,before+1,owners){
                    Ok(v)=>self.report.source_records[before].legacy_polyline_evidence=Some(v),
                    Err(e)=>self.report.source_records[before].legacy_polyline_evidence_unavailable=Some(e.to_string()),
                }
            }
        }
        Ok(())
    }

    fn visit_source_occurrence(
        &mut self,
        row: Record<'_, '_>,
        parent: Pose,
        parent_layer: &str,
        path: &[usize],
        source_lines: Option<(&[&str],&BTreeSet<String>)>,
        sequence_basis: Option<&'static str>,
    ) -> P<()> {
        if path.len() > 16 {
            return Err(ExactDxfProfileError::ExpansionLimit { stage: "INSERT recursion depth", count: path.len(), limit: 16, unit: "levels" });
        }
        self.expansion_mode.check_count("expanded source records", self.report.source_records.len().saturating_add(1))?;
        let (r, raw) = row;
        reserve_profile(&mut self.report.source_records, 1, "expanded source records")?;
        let i = self.report.source_records.len();
        let f = entity_geometry_fields(raw);
        let mut entry = SourceDisposition {
            ordinal: i + 1,
            line: r.line,
            kind: r.value.to_ascii_uppercase(),
            handle: None,
            layer: "0".into(),
            occurrence_path: path.to_vec(),
            array_cells: self.array_cells.clone(),
            source_insert_array: None,
            accepted_segments: 0,
            disposition: "pending".into(),
            reason: None,
            unused_open_terminal_bulge: None,
            source_only_retraced_span: None,
            wide_polyline_evidence: None,
            wide_polyline_evidence_unavailable: None,
            source_only_attributed_occurrence_expanded: None,
            source_attribute_sequence_owner_basis: None,
            solid_fill_evidence: None,
            solid_fill_evidence_unavailable: None,
            face_outline_evidence: None,
            face_outline_evidence_unavailable: None,
            legacy_polyline_evidence: None,
            legacy_polyline_evidence_unavailable: None,
            hatch_line_loop_evidence: None,
            hatch_line_loop_evidence_unavailable: None,
        };
        if let Ok(f) = &f {
            entry.handle = scalar(f, 5).ok().flatten().map(str::to_string);
        }
        self.report.source_records.push(entry);
        let f = match f {
            Ok(f) => f,
            Err(e) => {
                self.omit(i, e);
                return Ok(());
            }
        };
        let layer = match scalar(&f, 8) {
            Ok(v) => v.unwrap_or("0"),
            Err(e) => {
                self.omit(i, e);
                return Ok(());
            }
        };
        let declared = if layer == "0" { parent_layer } else { layer };
        let Some(effective) = decoded_name(declared) else {
            self.omit(i, "invalid layer name escape");
            return Ok(());
        };
        self.report.source_records[i].layer.clone_from(&effective);
        if !self.layers.contains(&effective.to_ascii_uppercase()) {
            self.omit(i, "missing or uncertified source layer");
            return Ok(());
        }
        if let Err(e) = require_model_space(&f) {
            self.omit(i, e);
            return Ok(());
        }
        let kind = r.value.to_ascii_uppercase();
        if kind == "INSERT" {
            let parsed_grid=insert_grid(&f);
            self.report.source_records[i].source_insert_array=parsed_grid.as_ref().ok().cloned().flatten();
            let ins = (|| -> R<(String, Option<crate::model::CadInsertArray>, Vec3, Vec3, Vec3, f64, Pose)> {
                let grid=parsed_grid?;
                let attached=integer(&f,66,Some(0))?;
                if attached!=0 && !(attached==1 && sequence_basis.is_some() && grid.is_none()) {
                    return Err(invalid("uncertified INSERT array or attributes"));
                }
                let name = scalar(&f, 2)?.ok_or(ExactCurveError::MissingGroup(2))?;
                let name = decoded_name(name).ok_or(invalid("invalid INSERT block name"))?.to_ascii_uppercase();
                let b = self.blocks.get(&name).ok_or(invalid("missing INSERT block"))?;
                if b.external {return Err(invalid("external or dependent INSERT definition"));}
                if self.active.contains(&name) {return Err(invalid("cyclic INSERT graph"));}
                let normal=oriented_normal(&f)?;
                let position=point(&f,10)?;
                let scale=Vec3::new(optional(&f,41,1.)?,optional(&f,42,1.)?,optional(&f,43,1.)?);
                let angle=optional(&f,50,0.)?;
                // Check boundary placements before traversing any cells. For
                // a normal INSERT this is exactly the old single placement.
                let base_pose=parent.compose(Pose::insert(normal,metric_point(position,self.scale)?,b.base,scale,angle)?)?;
                if let Some(grid)=&grid {
                    for cell in grid.corners().ok_or(invalid("invalid INSERT grid"))? {
                        let p=vector(grid.shifted_position(components(position),cell,angle).ok_or(invalid("INSERT array offset overflow or collapse"))?);
                        parent.compose(Pose::insert(normal,metric_point(p,self.scale)?,b.base,scale,angle)?)?;
                    }
                }
                Ok((name,grid,normal,position,scale,angle,base_pose))
            })();
            let (name,grid,normal,position,scale,angle,base_pose)=match ins {
                Ok(v)=>v,Err(e)=>{self.omit(i,e);return Ok(());}
            };
            self.used.insert(name.clone());
            self.active.insert(name.clone());
            let mut next=path.to_vec();next.push(i+1);
            let Some(block)=self.blocks.get(&name) else { self.omit(i,"missing block definition"); return Ok(()); };
            if block.rows.is_empty() {
                self.omit(i,"empty reachable block");
            } else {
                let count=grid.as_ref().and_then(|a|a.cell_count()).unwrap_or(1);
                if grid.is_some() {
                let records=count.checked_mul(block.rows.len()).and_then(|n|n.checked_add(self.report.source_records.len()))
                    .ok_or(ExactDxfProfileError::Allocation("INSERT array record count overflow"))?;
                self.expansion_mode.check_count("expanded INSERT array source records",records)?;
                }
                if let Some(grid)=&grid {
                    if !grid.unique_positions(components(position),angle)||
                        !unique_grid_world(grid,position,normal,block.base,scale,angle,self.scale,parent).unwrap_or(false){
                        self.omit(i,"INSERT array cells collapse or allocation failed");self.active.remove(&name);return Ok(());
                    }
                }
                self.report.source_records[i].disposition="expanded".into();
                if let Some(basis)=sequence_basis {
                    self.report.source_records[i].source_only_attributed_occurrence_expanded=Some(true);
                    self.report.source_records[i].source_attribute_sequence_owner_basis=Some(basis);
                }
                for index in 0..count {
                    let cell=grid.as_ref().and_then(|a|a.cell(index));
                    let pose=if index==0{Ok(base_pose)}else{(||->R<Pose>{
                        let shifted=if let Some((grid,cell))=grid.as_ref().zip(cell) {
                            vector(grid.shifted_position(components(position),cell,angle).ok_or(invalid("INSERT array offset overflow or collapse"))?)
                        } else {position};
                        parent.compose(Pose::insert(normal,metric_point(shifted,self.scale)?,block.base,scale,angle)?)
                    })()};
                    let pose=match pose {
                        Ok(v)=>v,Err(e)=>{self.omit(i,e);break;}
                    };
                    if let Some(cell)=cell {self.array_cells.push(ArraySourceCell{insert_ordinal:i+1,cell});}
                    self.visit_rows(&block.rows,pose,&effective,&next,source_lines)?;
                    if cell.is_some(){self.array_cells.pop();}
                }
            }
            self.active.remove(&name);
            return Ok(());
        }
        let geometry = (|| -> R<(Vec<(Option<(usize, usize)>, ExactDxfCurve)>, Option<f64>)> {
            if kind == "LINE" {
                no_thickness(&f)?;
                return Ok((vec![(
                    None,
                    parent.curve(line(
                        metric_point(point(&f, 10)?, self.scale)?,
                        metric_point(point(&f, 11)?, self.scale)?,
                    )?)?,
                )], None));
            }
            let paths = read_exact_dxf_paths(&kind, &f, self.scale)?.ok_or(invalid(
                "unsupported source entity in precise curve profile",
            ))?;
            let unused_open_terminal_bulge = paths.iter().find_map(|path| path.unused_open_terminal_bulge);
            let mut curves = Vec::new();
            for (index, path) in paths.into_iter().enumerate() {
                for c in path.segments {
                    curves.push((
                        path.hatch_flags.map(|flags| (index, flags)),
                        parent.curve(c)?,
                    ));
                }
            }
            Ok((curves, unused_open_terminal_bulge))
        })();
        match geometry {
            Err(e) => {
                if self.expansion_mode.is_evidence() && kind == "LWPOLYLINE"
                    && matches!(&e, ExactCurveError::InvalidGeometry("closed polyline retraces a single span"))
                {
                    if let Ok(curve) = super::paths::retraced_lwpolyline_source(&f, self.scale)
                        .and_then(|curve| parent.curve(curve))
                    {
                        // Finite source support is preserved, but the authored
                        // closed path still is not an exact closed boundary.
                        reserve_profile(&mut self.report.curves, 1, "retraced source span")?;
                        self.report.complete = false;
                        self.report.source_records[i].source_only_retraced_span = Some(true);
                        self.report.source_records[i].accepted_segments = 1;
                        self.report.source_records[i].disposition = "accepted".into();
                        self.report.curves.push(ExactDxfProfileCurve {
                            source_record: i + 1, segment: 0, boundary: None,
                            curve: curve.curve, domain: curve.domain,
                        });
                        return Ok(());
                    }
                }
                if kind == "LWPOLYLINE" && matches!(&e, ExactCurveError::Unsupported("nonzero LWPOLYLINE width")) {
                    let evidence = (|| -> R<WidePolylineSourceEvidence> {
                        let (raw_source, path) = super::paths::wide_polyline_source(&f,self.scale)?;
                        let unused_open_terminal_bulge=path.unused_open_terminal_bulge;
                        let normal=oriented_normal(&f)?;
                        let x=vector(tomo_dxf_arc::ocs::ocs_x(components(normal)));
                        let y=normal.cross(x);
                        let source_ocs_to_world=SourceOcsToWorld {
                            origin_metres:components(parent.point(normal * metric(raw_source.source_elevation,self.scale)?)?),
                            x_axis_metres_per_source_unit:components(parent.direction(x*self.scale)),
                            y_axis_metres_per_source_unit:components(parent.direction(y*self.scale)),
                        };
                        let world_centerline_metres=path.segments.into_iter().enumerate()
                            .map(|(segment,c)|{
                                let c=parent.curve(c)?;
                                Ok(ExactDxfProfileCurve {source_record:i+1,segment,boundary:None,curve:c.curve,domain:c.domain})
                            }).collect::<R<Vec<_>>>()?;
                        Ok(WidePolylineSourceEvidence {
                            raw_source,source_ocs_to_world,world_centerline_metres,unused_open_terminal_bulge,
                            boundary_geometry_verified:false,world_width_verified:false,
                        })
                    })();
                    match evidence {
                        Ok(v)=>self.report.source_records[i].wide_polyline_evidence=Some(v),
                        Err(e)=>self.report.source_records[i].wide_polyline_evidence_unavailable=Some(e.to_string()),
                    }
                }
                if kind=="HATCH" && source_lines.is_some() && matches!(&e,
                    ExactCurveError::InvalidGeometry("disconnected HATCH edge loop"|"collapsed or nonfinite line"|"degenerate linear HATCH ring"|"zero signed area for linear HATCH ring")) {
                    match hatch_line_loop_source_evidence(&f,self.scale,parent,i+1){
                        Ok(v)=>self.report.source_records[i].hatch_line_loop_evidence=Some(v),
                        Err(e)=>self.report.source_records[i].hatch_line_loop_evidence_unavailable=Some(e.to_string()),
                    }
                }
                if kind=="SOLID" {
                    match solid_fill_source_evidence(&f,self.scale,parent,i+1) {
                        Ok(v)=>self.report.source_records[i].solid_fill_evidence=Some(v),
                        Err(e)=>self.report.source_records[i].solid_fill_evidence_unavailable=Some(e.to_string()),
                    }
                }
                if kind=="3DFACE" {
                    match face_outline_source_evidence(&f,self.scale,parent,i+1) {
                        Ok(v)=>self.report.source_records[i].face_outline_evidence=Some(v),
                        Err(e)=>self.report.source_records[i].face_outline_evidence_unavailable=Some(e.to_string()),
                    }
                }
                self.omit(i, e);
            },
            Ok((curves, unused_open_terminal_bulge)) => {
                self.report.source_records[i].unused_open_terminal_bulge = unused_open_terminal_bulge;
                self.expansion_mode.check_count("expanded exact curves", self.report.curves.len().saturating_add(curves.len()))?;
                reserve_profile(&mut self.report.curves, curves.len(), "expanded exact curves")?;
                self.report.source_records[i].accepted_segments = curves.len();
                self.report.source_records[i].disposition = "accepted".into();
                self.report
                    .curves
                    .extend(
                        curves
                            .into_iter()
                            .enumerate()
                            .map(|(segment, (boundary, c))| ExactDxfProfileCurve {
                                source_record: i + 1,
                                segment,
                                boundary,
                                curve: c.curve,
                                domain: c.domain,
                            }),
                    );
            }
        }
        Ok(())
    }
}
pub fn inspect_exact_dxf_geometry(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<ExactDxfProfileReport> {
    inspect_profile(input, policy, false, &[]).map(|(report, _)| report)
}

/// Add a bounded accounting of excluded block contents for a separately
/// reviewed partial import, without changing the strict read's scope.
pub fn inspect_exact_dxf_for_review(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<(ExactDxfProfileReport, Vec<ExactDxfExcludedBlock>)> {
    inspect_profile(input, policy, true, &[])
}

// Validate the same encoding and drawing units for geometry and source-only audit.
fn checked_header(
    requires_modern: bool,
    header: &[TextPair<'_>],
    policy: ExactDxfUnitPolicy,
) -> P<(Option<i32>, crate::model::CadUnits)> {
    if requires_modern {
        let ver = header
            .windows(2)
            .find(|p| p[0].code == 9 && p[0].value == "$ACADVER" && p[1].code == 1)
            .map(|p| p[1].value);
        if !matches!(ver, Some("AC1021" | "AC1024" | "AC1027" | "AC1032")) {
            return Err(ExactDxfProfileError::Encoding);
        }
    }
    let source_insunits = document_insunits(header)?;
    let resolved_units = resolve_document_units(source_insunits, policy)?;
    Ok((source_insunits, resolved_units))
}

/// Read-only occurrence evidence, distinct from strict geometry import.
pub fn inspect_exact_dxf_source_occurrences(
    input:&[u8], policy:ExactDxfUnitPolicy,
) -> P<ExactDxfProfileReport> {
    inspect_profile_impl(&strict_dxf_text(input)?,policy,false,&[],true).map(|(report,_)|report)
}

fn inspect_profile(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
    inventory_excluded_blocks: bool,
    attributed: &[source_audit::AttributedInsert],
) -> P<(ExactDxfProfileReport, Vec<ExactDxfExcludedBlock>)> {
    inspect_profile_impl(&strict_dxf_text(input)?,policy,inventory_excluded_blocks,attributed,false)
}
fn inspect_profile_impl(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    inventory_excluded_blocks: bool,
    attributed: &[source_audit::AttributedInsert],
    include_ordinary_attributed:bool,
) -> P<(ExactDxfProfileReport, Vec<ExactDxfExcludedBlock>)> {
    let text = source.text();
    let pairs = profile_text_pairs(text)?;
    let sections = sections(&pairs)?;
    let source_lines=include_ordinary_attributed.then(||text.lines().collect::<Vec<_>>());
    inspect_profile_framed(source, policy, inventory_excluded_blocks, attributed, include_ordinary_attributed, &sections, source_lines.as_deref(), ExpansionMode::Strict)
}

// Independent geometry and source-label evidence share only source framing.
// Their native coordinate policies and traversal semantics remain distinct.
fn inspect_profile_framed(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    inventory_excluded_blocks: bool,
    attributed: &[source_audit::AttributedInsert],
    include_ordinary_attributed: bool,
    sections: &BTreeMap<&str, &[TextPair<'_>]>,
    source_lines: Option<&[&str]>,
    expansion_mode: ExpansionMode,
) -> P<(ExactDxfProfileReport, Vec<ExactDxfExcludedBlock>)> {
    let text=source.text();
    let header = sections.get("HEADER").copied().unwrap_or_default();
    let (source_insunits, resolved_units) = checked_header(!source.is_transcoded() && !text.is_ascii(), header, policy)?;
    let scale = resolved_units.to_meters_factor();
    let mut layers = BTreeSet::from(["0".to_string()]);
    let mut authored_layers = BTreeSet::new();
    let row_limit = expansion_mode.source_record_limit();
    for (r, raw) in records_limited(sections.get("TABLES").copied().unwrap_or_default(), row_limit)? {
        if r.value == "LAYER" {
            let f =
                entity_geometry_fields(raw).map_err(|_| syntax(r.line, "invalid layer record"))?;
            let name = scalar(&f, 2)
                .map_err(|_| syntax(r.line, "invalid layer name"))?
                .and_then(decoded_name)
                .ok_or_else(|| syntax(r.line, "missing or invalid layer name"))?
                .to_ascii_uppercase();
            if !authored_layers.insert(name.clone()) {
                return Err(syntax(r.line, "duplicate layer name").into());
            }
            layers.insert(name);
        }
    }
    let blocks = block_map_limited(sections.get("BLOCKS").copied().unwrap_or_default(), scale, row_limit)?;
    let mut reader = Reader {
        expansion_mode,
        array_cells: vec![],
        scale,
        blocks: &blocks,
        layers,
        active: BTreeSet::new(),
        used: BTreeSet::new(),
        report: ExactDxfProfileReport {
            source_insunits,
            resolved_units,
            metres_per_source_unit: scale,
            source_records: vec![],
            curves: vec![],
            unreferenced_blocks: vec![],
            complete: true,
        },
    };
    let roots = records_limited(sections["ENTITIES"], row_limit)?;
    let owners=if include_ordinary_attributed {source_block_record_handles(sections.get("TABLES").copied().unwrap_or_default())} else {BTreeSet::new()};
    reader.visit_rows(&roots,Pose::identity(),"0",&[],source_lines.map(|lines|(lines,&owners)))?;
    if !attributed.is_empty() {
        let owners =
            attributed::block_record_owners(sections.get("TABLES").copied().unwrap_or_default())?;
        reader.expand_attributed(&roots, attributed, &owners)?;
    }
    reader.report.unreferenced_blocks = blocks
        .keys()
        .filter(|k| !reader.used.contains(*k))
        .cloned()
        .collect();
    let mut excluded = Vec::new();
    if inventory_excluded_blocks {
        let mut counted = reader.report.source_records.len();
        for name in &reader.report.unreferenced_blocks {
            let rows = &blocks[name].rows;
            counted = counted.saturating_add(rows.len());
            if counted > CAP {
                return Err(ExactDxfProfileError::Limit);
            }
            let reason = if name
                .strip_prefix("*PAPER_SPACE")
                .is_some_and(|suffix| suffix.bytes().all(|b| b.is_ascii_digit()))
            {
                "paper_space_block"
            } else {
                "unexpanded_block_definition"
            };
            let records = rows
                .iter()
                .map(|&(marker, fields)| {
                    // Malformed nested metadata is still accounted for.
                    let handle = entity_geometry_fields(fields)
                        .ok()
                        .and_then(|fields| scalar(&fields, 5).ok().flatten().map(str::to_owned));
                    ExactDxfExcludedBlockRecord {
                        line: marker.line,
                        kind: marker.value.to_ascii_uppercase(),
                        handle,
                    }
                })
                .collect();
            excluded.push(ExactDxfExcludedBlock {
                block: name.clone(),
                reason,
                records,
            });
        }
    }
    Ok((reader.report, excluded))
}

/// Complete geometry and label evidence for an immutable local page packet.
/// Parse bounded source group framing and index original raw lines once,
/// rather than running two full source tokenization passes.
pub fn inspect_exact_dxf_source_pages_local(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    include_ordinary_attributed: bool,
) -> P<(ExactDxfProfileReport, label_locator::DxfLabelLocatorPage)> {
    inspect_source_pages_with_mode(source, policy, include_ordinary_attributed, ExpansionMode::Strict)
}

fn inspect_source_pages_with_mode(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    include_ordinary_attributed: bool,
    mode: ExpansionMode,
) -> P<(ExactDxfProfileReport, label_locator::DxfLabelLocatorPage)> {
    let text=source.text();
    let pairs=profile_text_pairs_mode(text, mode)?;
    let sections=sections(&pairs)?;
    let lines=framed_source_lines(text)?;
    let (geometry, _)=inspect_profile_framed(source,policy,false,&[],include_ordinary_attributed,
        &sections,include_ordinary_attributed.then_some(lines.as_slice()),mode)?;
    let labels=label_locator::collect_all_framed(policy,&sections,&lines,mode)?;
    Ok((geometry,labels))
}

/// Explicit source-only geometry and per-label encoding evidence; never an
/// import candidate, even if all independent geometry rows are certifiable.
pub fn inspect_exact_dxf_source_pages_evidence(
    source:&LocalDxfEvidence<'_>, policy:ExactDxfUnitPolicy, include_ordinary_attributed:bool
) -> P<(ExactDxfProfileReport,label_locator::DxfLabelLocatorPage)> {
    let (geometry,mut labels)=inspect_source_pages_with_mode(source.source(),policy,include_ordinary_attributed,ExpansionMode::Evidence)?;
    for row in &mut labels.rows { source.mark(row); }
    Ok((geometry,labels))
}
pub fn inspect_exact_dxf_geometry_local(source:&LocalDxfText<'_>,policy:ExactDxfUnitPolicy)->P<ExactDxfProfileReport>{
    inspect_profile_impl(source,policy,false,&[],false).map(|(report,_)|report)
}
pub fn inspect_exact_dxf_source_occurrences_local(source:&LocalDxfText<'_>,policy:ExactDxfUnitPolicy)->P<ExactDxfProfileReport>{
    inspect_profile_impl(source,policy,false,&[],true).map(|(report,_)|report)
}
pub fn inspect_exact_dxf_for_review_local(source:&LocalDxfText<'_>,policy:ExactDxfUnitPolicy)->P<(ExactDxfProfileReport,Vec<ExactDxfExcludedBlock>)>{
    inspect_profile_impl(source,policy,true,&[],false)
}
pub fn read_exact_dxf_geometry_local(source:&LocalDxfText<'_>,policy:ExactDxfUnitPolicy)->P<ExactDxfProfileReport>{
    require_complete(inspect_exact_dxf_geometry_local(source,policy)?)
}

pub fn read_exact_dxf_geometry(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> P<ExactDxfProfileReport> {
    require_complete(inspect_exact_dxf_geometry(input, policy)?)
}
fn require_complete(r:ExactDxfProfileReport)->P<ExactDxfProfileReport>{
    if !r.complete {
        return Err(ExactDxfProfileError::Incomplete(
            r.source_records
                .iter()
                .filter(|x| x.reason.is_some())
                .count(),
        ));
    }
    Ok(r)
}

#[cfg(test)]
mod hatch_line_source_tests {
    use super::*;
    #[test]
    fn genuine_ring_zero_span_and_open_gap_remain_distinct() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nHATCH\n5\n1\n8\n0\n10\n0\n20\n0\n30\n0\n91\n3\n92\n1\n93\n4\n72\n1\n10\n0\n20\n0\n11\n100\n21\n0\n72\n1\n10\n100\n20\n0\n11\n100\n21\n0\n72\n1\n10\n100\n20\n0\n11\n100\n21\n100\n72\n1\n10\n100\n20\n100\n11\n0\n21\n0\n97\n0\n92\n1\n93\n3\n72\n1\n10\n0.0000001\n20\n0\n11\n100\n21\n0\n72\n1\n10\n100\n20\n0\n11\n100\n21\n100\n72\n1\n10\n100\n20\n100\n11\n0\n21\n0\n97\n0\n92\n1\n93\n3\n72\n1\n10\n1\n20\n0\n11\n100\n21\n0\n72\n1\n10\n100\n20\n0\n11\n100\n21\n100\n72\n1\n10\n100\n20\n100\n11\n0\n21\n0\n97\n0\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_source_occurrences(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let evidence=report.source_records[0].hatch_line_loop_evidence.as_ref().unwrap();
        assert_eq!(evidence.len(),3);
        assert_eq!(evidence[0].zero_length_edge_count,1);
        assert_eq!(evidence[0].raw_edges.len(),4);
        assert_eq!(evidence[0].world_line_edges.len(),3);
        assert!(evidence[0].closed_exact_source_ring && evidence[0].nominal_closed_candidate);
        assert!(!evidence[1].closed_exact_source_ring && evidence[1].nominal_closed_candidate);
        assert_eq!(evidence[1].max_source_gap,1e-7);
        assert!(!evidence[2].closed_exact_source_ring && !evidence[2].nominal_closed_candidate);
        assert_eq!(evidence[2].max_source_gap,1.);
        assert!(evidence.iter().all(|e|!e.fill_boundary_verified));
        assert!(report.curves.is_empty() && !report.complete);
        assert!(inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap().source_records[0].hatch_line_loop_evidence.is_none());
    }
}

#[cfg(test)]
mod legacy_polyline_source_tests {
    use super::*;
    #[test]
    fn authored_3d_closed_and_2d_bulged_sequences_are_source_only() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nPOLYLINE\n5\n1\n8\n0\n70\n9\n10\n0\n20\n0\n30\n0\n0\nVERTEX\n5\n2\n330\n1\n70\n32\n10\n0\n20\n0\n30\n100\n0\nVERTEX\n5\n3\n330\n1\n70\n32\n10\n4000\n20\n0\n30\n100\n0\nVERTEX\n5\n4\n330\n1\n70\n32\n10\n4000\n20\n3000\n30\n100\n0\nVERTEX\n5\n5\n330\n1\n70\n32\n10\n0\n20\n3000\n30\n100\n0\nSEQEND\n5\n6\n330\n1\n0\nPOLYLINE\n5\n7\n8\n0\n70\n0\n10\n0\n20\n0\n30\n200\n40\n20\n41\n40\n0\nVERTEX\n5\n8\n330\n7\n10\n0\n20\n0\n30\n0\n42\n0.5\n0\nVERTEX\n5\n9\n330\n7\n10\n4000\n20\n0\n30\n0\n42\n0.75\n0\nSEQEND\n5\nA\n330\n7\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_source_occurrences(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let rows=report.source_records.iter().filter(|r|r.kind=="POLYLINE").collect::<Vec<_>>();
        let a=rows[0].legacy_polyline_evidence.as_ref().unwrap();
        assert!(a.authored_closed && !a.solid_3d_verified);
        assert_eq!(a.coordinate_basis,"wcs_in_containing_space");
        assert_eq!(a.world_centerline_metres.len(),4);
        let b=rows[1].legacy_polyline_evidence.as_ref().unwrap();
        assert_eq!(b.coordinate_basis,"ocs_in_containing_space");
        assert_eq!(b.source_elevation,200.);
        assert_eq!(b.source_default_start_width,Some(20.));
        assert_eq!(b.unused_open_terminal_bulge,Some(0.75));
        assert!(matches!(b.world_centerline_metres[0].curve,Curve3D::Arc{..}));
        assert_eq!(b.world_centerline_metres.len(),1);
        assert!(report.curves.is_empty() && !report.complete);
        assert!(inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap().source_records.iter().all(|r|r.legacy_polyline_evidence.is_none()));
    }
}

#[cfg(test)]
mod solid_fill_evidence_tests {
    use super::*;
    #[test]
    fn filled_quad_and_triangle_preserve_native_ocs_outline_but_not_volume() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nSOLID\n5\n1\n8\n0\n10\n0\n20\n0\n30\n10\n11\n4000\n21\n0\n31\n10\n12\n0\n22\n3000\n32\n10\n13\n4000\n23\n3000\n33\n10\n0\nSOLID\n5\n2\n8\n0\n10\n0\n20\n0\n11\n4000\n21\n0\n12\n0\n22\n3000\n13\n0\n23\n3000\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(report.curves.is_empty() && !report.complete);
        assert_eq!(report.source_records.len(),2);
        let quad=report.source_records[0].solid_fill_evidence.as_ref().unwrap();
        assert_eq!(quad.outline_corner_groups,[10,11,13,12]);
        assert_eq!(quad.world_outline_metres,vec![[0.,0.,0.01],[4.,0.,0.01],[4.,3.,0.01],[0.,3.,0.01]]);
        assert_eq!(quad.outline_segments.len(),4);
        assert!(!quad.solid_3d_verified && !quad.building_component_boundary_verified);
        let tri=report.source_records[1].solid_fill_evidence.as_ref().unwrap();
        assert_eq!(tri.outline_corner_groups,[10,11,12]);
        assert_eq!(tri.outline_segments.len(),3);
        assert!(read_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).is_err());
        let crossed=input.replace("13\n4000\n23\n3000","13\n-4000\n23\n3000");
        let report=inspect_exact_dxf_geometry(crossed.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(report.source_records[0].solid_fill_evidence.is_none());
        assert!(report.source_records[0].solid_fill_evidence_unavailable.is_some());
    }
}

#[cfg(test)]
mod face_outline_evidence_tests {
    use super::*;
    #[test]
    fn actual_face_wcs_edges_and_hidden_flags_are_retained_without_surface_import(){
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\n3DFACE\n5\n1\n8\n0\n10\n0\n20\n0\n30\n100\n11\n4000\n21\n0\n31\n100\n12\n4000\n22\n3000\n32\n100\n13\n0\n23\n3000\n33\n100\n70\n5\n0\n3DFACE\n5\n2\n8\n0\n10\n0\n20\n0\n11\n4000\n21\n0\n12\n0\n22\n3000\n13\n0\n23\n3000\n70\n8\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(report.curves.is_empty()&&!report.complete);
        let q=report.source_records[0].face_outline_evidence.as_ref().unwrap();
        assert!(q.source_planar_convex_outline_candidate);
        assert_eq!(q.world_outline_metres,vec![[0.,0.,0.1],[4.,0.,0.1],[4.,3.,0.1],[0.,3.,0.1]]);
        assert_eq!(q.outline_segment_invisible,vec![true,false,true,false]);
        assert_eq!(q.outline_segments.len(),4);
        assert!(!q.building_component_boundary_verified&&!q.solid_3d_verified);
        let t=report.source_records[1].face_outline_evidence.as_ref().unwrap();
        assert!(t.source_triangle_fourth_corner_repeated&&t.source_planar_convex_outline_candidate);
        assert_eq!(t.outline_segment_source_edge_indices,[0,1,3]);
        assert_eq!(t.outline_segment_invisible,[false,false,true]);
        assert!(read_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).is_err());
        let skewed=input.replace("13\n0\n23\n3000\n33\n100","13\n0\n23\n3000\n33\n200");
        let report=inspect_exact_dxf_geometry(skewed.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let q=report.source_records[0].face_outline_evidence.as_ref().unwrap();
        assert!(!q.source_planar_convex_outline_candidate);
        assert_eq!(q.outline_segments.len(),4);
        // Actual parent transform, not OCS or a flattened XY approximation.
        let f=vec![(10,"0".into()),(20,"0".into()),(11,"4".into()),(21,"0".into()),
          (12,"4".into()),(22,"3".into()),(13,"0".into()),(23,"3".into())];
        let p=Pose::insert(Vec3::unit_z(),Vec3::new(10.,20.,0.),Vec3::zero(),Vec3::new(2.,1.,1.),90.).unwrap();
        let e=face_outline_source_evidence(&f,1.,p,1).unwrap();
        assert_eq!(e.world_outline_metres,vec![[10.,20.,0.],[10.,28.,0.],[7.,28.,0.],[7.,20.,0.]]);
    }
}

#[cfg(test)]
mod wide_polyline_evidence_tests {
    use super::*;
    #[test]
    fn width_stroke_reports_exact_centerline_without_admitting_boundary() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n5\n1\n8\n0\n90\n3\n70\n0\n43\n150\n10\n0\n20\n0\n40\n100\n41\n200\n42\n0.5\n10\n4000\n20\n0\n40\n200\n41\n300\n10\n4000\n20\n3000\n42\n0.75\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(!report.complete);
        assert!(report.curves.is_empty());
        let row=&report.source_records[0];
        assert_eq!(row.accepted_segments,0);
        assert_eq!(row.disposition,"omitted");
        let evidence=row.wide_polyline_evidence.as_ref().unwrap();
        assert_eq!(evidence.source_ocs_to_world.origin_metres,[0.,0.,0.]);
        assert_eq!(evidence.source_ocs_to_world.x_axis_metres_per_source_unit,[0.001,0.,0.]);
        assert_eq!(evidence.source_ocs_to_world.y_axis_metres_per_source_unit,[0.,0.001,0.]);
        assert_eq!(evidence.raw_source.source_constant_width,Some(150.));
        assert_eq!(evidence.raw_source.vertices[0].source_start_width,Some(100.));
        assert_eq!(evidence.raw_source.vertices[0].source_end_width,Some(200.));
        assert_eq!(evidence.raw_source.vertices[0].source_bulge,Some(0.5));
        assert_eq!(evidence.unused_open_terminal_bulge,Some(0.75));
        assert_eq!(evidence.world_centerline_metres.len(),2);
        assert!(matches!(evidence.world_centerline_metres[0].curve,Curve3D::Arc{..}));
        assert!(matches!(evidence.world_centerline_metres[1].curve,Curve3D::Line{..}));
        assert!(!evidence.boundary_geometry_verified && !evidence.world_width_verified);
        assert!(read_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).is_err());
    }

    #[test]
    fn wide_centerline_reports_actual_nonuniform_rotated_block_basis() {
        let input="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nWIDE\n10\n10\n20\n20\n30\n0\n0\nLWPOLYLINE\n5\n1\n8\n0\n90\n2\n70\n0\n43\n120\n10\n10\n20\n20\n10\n1010\n20\n20\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n5\n2\n8\n0\n2\nWIDE\n10\n1000\n20\n2000\n30\n0\n41\n2\n42\n3\n43\n1\n50\n90\n0\nENDSEC\n0\nEOF\n";
        let report=inspect_exact_dxf_geometry(input.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let row=report.source_records.iter().find(|r|r.kind=="LWPOLYLINE").unwrap();
        let evidence=row.wide_polyline_evidence.as_ref().unwrap();
        assert_eq!(evidence.source_ocs_to_world.x_axis_metres_per_source_unit,[0.,0.002,0.]);
        assert_eq!(evidence.source_ocs_to_world.y_axis_metres_per_source_unit,[-0.003,0.,0.]);
        assert_eq!(row.occurrence_path.len(),1);
        assert!(!evidence.world_width_verified);
        assert_eq!(evidence.world_centerline_metres.len(),1);
        let Curve3D::Line{start,end}=evidence.world_centerline_metres[0].curve else {panic!("expected exact line")};
        assert!((start.x-1.).abs()<1e-12 && (start.y-2.).abs()<1e-12);
        assert!((end.x-1.).abs()<1e-12 && (end.y-4.).abs()<1e-12);
    }
}

#[cfg(test)]
mod j2_tests {
    use super::*;
    const M: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-m-geometry.dxf");
    const MM: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-mm-geometry.dxf");
    const DIRTY: &[u8] = include_bytes!("../tests/fixtures/j2/dxf-m-dirty.dxf");
    #[test]
    fn genuine_independently_authored_nested_insert_bulge_and_units() {
        let mut reports = vec![];
        for f in [M, MM] {
            let r = read_exact_dxf_geometry(f, ExactDxfUnitPolicy::RequireInsunits).unwrap();
            assert!(r.complete, "{:?}", r.source_records);
            assert!(
                r.source_records
                    .iter()
                    .filter(|x| x.kind == "INSERT" && x.disposition == "expanded")
                    .count()
                    >= 2
            );
            assert!(r.curves.iter().any(|c| matches!(c.curve,Curve3D::Line{start,end} if start==Vec3::new(17.,32.,0.)&&end==Vec3::new(13.,32.,0.))));
            assert!(
                r.curves
                    .iter()
                    .filter(|c| matches!(&c.curve, Curve3D::Arc { .. }))
                    .count()
                    >= 2
            );
            reports.push(r.curves);
        }
        assert_eq!(reports[0].len(), reports[1].len());
        for (a, b) in reports[0].iter().zip(&reports[1]) {
            assert_eq!(a.curve, b.curve);
        }
    }
    #[test]
    fn genuine_dirty_source_inventory_and_strict_refusal() {
        let r = inspect_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(!r.complete);
        assert!(r
            .source_records
            .iter()
            .any(|x| x.kind == "TEXT" && x.disposition == "omitted"));
        assert!(r
            .source_records
            .iter()
            .any(|x| x.kind == "POINT" && x.disposition == "omitted"));
        assert!(matches!(
            read_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits),
            Err(ExactDxfProfileError::Incomplete(_))
        ));
        assert_eq!(
            r,
            inspect_exact_dxf_geometry(DIRTY, ExactDxfUnitPolicy::RequireInsunits).unwrap()
        );
    }
    #[test]
    fn invalid_line_layer_encoding_and_units_no_silent_drop() {
        let t=b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n0\n21\n0\n0\nLINE\n8\nMISSING\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDSEC\n0\nEOF\n";
        let r = inspect_exact_dxf_geometry(t, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert!(!r.complete && r.curves.is_empty());
        assert_eq!(r.source_records.len(), 2);
        assert!(r.source_records.iter().all(|i| i.reason.is_some()));
        assert!(read_exact_dxf_geometry(t, ExactDxfUnitPolicy::RequireInsunits).is_err());
        assert!(inspect_exact_dxf_geometry(
            t,
            ExactDxfUnitPolicy::Explicit(crate::model::CadUnits::Millimeters)
        )
        .is_err());
        assert!(matches!(
            inspect_exact_dxf_geometry(&[0xff, 0xfe], ExactDxfUnitPolicy::RequireInsunits),
            Err(ExactDxfProfileError::Encoding)
        ));
    }
}

#[cfg(test)]
mod source_expansion_budget_tests {
    use super::*;
    use std::fmt::Write;

    fn repeated_blocks(leaves: usize, instances: usize) -> String {
        let mut text = String::from("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n5\n1\n2\nREPEAT\n8\n0\n10\n0\n20\n0\n30\n0\n");
        for i in 0..leaves {
            write!(&mut text, "0\nLINE\n5\n{:X}\n8\n0\n10\n0\n20\n{}\n30\n0\n11\n1000\n21\n{}\n31\n0\n", i + 2, i, i).unwrap();
        }
        text.push_str("0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        for i in 0..instances {
            write!(&mut text, "0\nINSERT\n5\n{:X}\n8\n0\n2\nREPEAT\n10\n{}\n20\n0\n30\n0\n", leaves+i+100, i*2000).unwrap();
        }
        text.push_str("0\nENDSEC\n0\nEOF\n");
        text
    }

    #[test]
    fn source_evidence_preserves_small_strict_profile_and_actual_allocation_errors() {
        let authored = repeated_blocks(4, 3);
        let source = decode_local_dxf(authored.as_bytes()).unwrap();
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        let actual = inspect_exact_dxf_source_pages_evidence(&decode_local_dxf_evidence(authored.as_bytes()).unwrap(),policy,false).unwrap();
        let old = inspect_exact_dxf_source_pages_local(&source,policy,false).unwrap();
        assert_eq!(actual.0, old.0);
        assert_eq!(actual.1.eligible, old.1.eligible);
        assert_eq!(actual.1.rows.len(), old.1.rows.len());
        // An actual capacity overflow is an error, never a guessed quota.
        let mut v: Vec<u8> = Vec::new();
        assert!(matches!(reserve_profile(&mut v, usize::MAX, "test capacity overflow"), Err(ExactDxfProfileError::Allocation("test capacity overflow"))));
    }

    #[test]
    fn evidence_source_framing_and_file_bytes_have_no_editor_ceiling() {
        // An actual framing traversal across the former total group count
        // limit, independent of semantic section/geometry validation.
        let groups = MAX_PROFILE_GROUPS + 1;
        let framed = "40\n0\n".repeat(groups);
        assert_eq!(profile_text_pairs_mode(&framed, ExpansionMode::Evidence).unwrap().len(), groups);
        assert!(matches!(profile_text_pairs(&framed), Err(ExactDxfProfileError::ExpansionLimit {stage:"source group framing",..})));
        drop(framed);

        // Valid large source with many authored comments and a real repeated
        // block occurrence. Comments do not manufacture geometric evidence.
        let small = repeated_blocks(1, 1);
        let comment = format!("999\n{}\n", "x".repeat(200));
        let mut large = String::new();
        let n = BYTES / comment.len() + 1;
        large.try_reserve(n * comment.len() + small.len()).unwrap();
        for _ in 0..n { large.push_str(&comment); }
        large.push_str(&small);
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        assert!(large.len() > BYTES);
        assert!(matches!(decode_local_dxf(large.as_bytes()), Err(ExactDxfProfileError::Limit)));
        let source = decode_local_dxf_evidence(large.as_bytes()).unwrap();
        let (geometry, labels) = inspect_exact_dxf_source_pages_evidence(&source, policy, false).unwrap();
        assert_eq!(geometry.source_records.len(), 2);
        assert_eq!(geometry.curves.len(), 1);
        assert_eq!(labels.eligible, 1);
        assert!(geometry.complete);
    }

    #[test]
    fn paged_source_expansion_exceeds_editor_record_and_curve_cap() {
        let (leaves, instances) = (650, 620);
        let authored = repeated_blocks(leaves, instances);
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        let strict = read_exact_dxf_geometry(authored.as_bytes(), policy);
        assert!(matches!(strict, Err(ExactDxfProfileError::ExpansionLimit {stage: "expanded source records" | "expanded exact curves",..})));
        let source = decode_local_dxf_evidence(authored.as_bytes()).unwrap();
        let (geometry, labels) = inspect_exact_dxf_source_pages_evidence(&source, policy, false).unwrap();
        assert_eq!(geometry.source_records.len(), instances * (leaves + 1));
        assert_eq!(geometry.curves.len(), instances * leaves);
        assert!(geometry.complete);
        assert_eq!(labels.eligible, instances);
        assert_eq!(labels.rows.len(), instances);
        assert!(labels.next_offset.is_none());
        let first=&geometry.curves[0]; let last=geometry.curves.last().unwrap();
        assert_eq!(first.source_record,2);
        assert_eq!(last.source_record,geometry.source_records.len());
        assert_ne!(geometry.source_records[first.source_record-1].occurrence_path,
            geometry.source_records[last.source_record-1].occurrence_path);
        assert!(matches!((&first.curve,&last.curve),(Curve3D::Line{..},Curve3D::Line{..})));
    }
}

#[cfg(test)]
mod retraced_source_span_tests {
    use super::*;

    #[test]
    fn source_only_retraced_straight_span_preserves_occurrence_and_strict_rejection() {
        let source = concat!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n",
            "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n5\n1\n2\nSTROKE\n8\n0\n10\n0\n20\n0\n30\n0\n",
            "0\nLWPOLYLINE\n5\n2\n8\n0\n90\n2\n70\n1\n10\n0\n20\n0\n10\n3000\n20\n4000\n",
            "0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
            "0\nINSERT\n5\n3\n8\n0\n2\nSTROKE\n10\n1000\n20\n2000\n30\n500\n",
            "0\nINSERT\n5\n4\n8\n0\n2\nSTROKE\n10\n6000\n20\n2000\n30\n500\n",
            "0\nLWPOLYLINE\n5\n5\n8\n0\n90\n2\n70\n1\n10\n0\n20\n0\n42\n0.5\n10\n3000\n20\n4000\n42\n-0.5\n",
            "0\nLWPOLYLINE\n5\n6\n8\n0\n90\n2\n70\n1\n10\n0\n20\n0\n10\n0\n20\n0\n",
            "0\nLWPOLYLINE\n5\n7\n8\n0\n90\n2\n70\n0\n10\n0\n20\n0\n10\n3000\n20\n4000\n",
            "0\nENDSEC\n0\nEOF\n"
        );
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        let strict = inspect_exact_dxf_geometry(source.as_bytes(), policy).unwrap();
        assert_eq!(strict.curves.len(), 1);
        assert!(read_exact_dxf_geometry(source.as_bytes(), policy).is_err());
        let local = decode_local_dxf_evidence(source.as_bytes()).unwrap();
        let (actual, _) = inspect_exact_dxf_source_pages_evidence(&local, policy, false).unwrap();
        assert!(!actual.complete);
        assert_eq!(actual.curves.len(), 3);
        let rows: Vec<_> = actual.source_records.iter()
            .filter(|r| r.source_only_retraced_span == Some(true)).collect();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.kind=="LWPOLYLINE" && r.handle.as_deref()==Some("2")
            && r.accepted_segments==1 && r.disposition=="accepted" && r.reason.is_none()));
        assert_ne!(rows[0].occurrence_path, rows[1].occurrence_path);
        assert_eq!(rows[0].line, rows[1].line);
        for (i, x) in [1., 6.].into_iter().enumerate() {
            let c=actual.curves.iter().find(|c| c.source_record==rows[i].ordinal).unwrap();
            assert_eq!(c.segment, 0);
            assert!(c.boundary.is_none());
            assert!(matches!(&c.curve, Curve3D::Line {start,end}
                if *start == Vec3::new(x,2.,0.5) && *end == Vec3::new(x+3.,6.,0.5)));
        }
        for handle in ["5", "6"] {
            let r=actual.source_records.iter().find(|r| r.handle.as_deref()==Some(handle)).unwrap();
            assert_eq!(r.disposition, "omitted");
            assert!(r.source_only_retraced_span.is_none());
        }
        assert_eq!(actual.curves.last().unwrap().curve, strict.curves[0].curve);
    }
}
