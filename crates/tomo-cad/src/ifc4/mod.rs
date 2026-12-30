//! Explicit, bounded IFC4 ADD2 TC1 export. No inferred BIM semantics,
//! tessellation, scene-graph flattening or invented material/quantity data.
mod advanced;
mod curve_annotations;
mod geometry;
mod analytic_sweep;
mod import;
mod import_geometry;
mod import_legacy;
mod logical_exchange;
mod native_source;
pub use logical_exchange::{
    compose_factorized_logical_exchange, compose_factorized_logical_exchange_with_openings,
    verify_logical_net_openings, Ifc4FactorManifest, Ifc4LogicalOpening, Ifc4LogicalProduct,
    LogicalNetOpeningProof,
};
mod read_spf;
mod program_spatial;
pub use program_spatial::{read_program_spatial_catalog, ProgramSpatialCatalog, ProgramSpatialClass, ProgramSpatialEntry};
mod lint;
mod lint_context;
mod lint_geometry;
mod lint_relations;
pub use lint::{lint_ifc, IfcLintReport, LintIssue, LintLevel, LintProduct, LintStatus, Severity};
pub use lint_geometry::LintGeometry;
pub mod workbench;
pub mod native_block_exchange;
pub use import::{
    read_factorized_ifc_document, reexport_factorized_ifc_document, FactorizedIfcDocument, FactorizedIfcOpening, FactorizedIfcPart, FactorizedIfcProduct,
    read_ifc4, read_ifc4_planar_exchange, read_ifc_native_source, read_ifc_local_file, Ifc4Import, Ifc4ImportedQuantity,
    Ifc4OpeningBinding, IfcSourceLabel, IfcSourceLabelSet, IfcSourceMetadataRow, IfcSourceMetadataValue,
};
pub use native_source::{
    prepare_ifc4_source, prepare_ifc_file_source, prepare_ifc_local_file_source, IfcNativeSource,
    IfcNativeSourceError, IfcSourceProduct, IFC_SOURCE_BUNDLE_SCHEMA,
    MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES, MAX_IFC_SOURCE_CHECKPOINT_BYTES,
};
mod orthogonal;
mod spf;
mod semantics;
use semantics::{assembly_class_allowed, assembly_member_allowed, validate_predefined_type};

use serde::{Deserialize, Serialize};
use spf::{real, reference_list, string, Ref, Spf};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{measure::measure, BodyId, BrepBodyV2, RigidPlacement};

/// Common byte ceiling for native IFC SPF syntax admission. Transport-specific
/// limits (e.g. MCP frames) remain separate and may be tighter.
pub const MAX_IFC4_SPF_BYTES: usize = 128 * 1024 * 1024;

/// A native IFC exchange can have many world occurrences of shared local bodies.
/// The local editable IFC importer has a separate actual native batch budget.
pub const MAX_IFC4_PRODUCTS: usize = 65_536;
const MAX_OBJECTS: usize = MAX_IFC4_PRODUCTS;
// The syntax budget is separate from the product count: exact geometry,
// materials and quantities each introduce additional SPF records.
const MAX_IFC4_SPF_ROWS: usize = 2_000_000;
const MAX_IDENTIFIER_BYTES: usize = 255;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Ifc4Error {
    #[error("invalid IFC4 source: {0}")]
    Invalid(&'static str),
    #[error("unsupported IFC4 source: {0}")]
    Unsupported(&'static str),
    #[error("IFC2X3 source refused: {0}")]
    Ifc2x3Profile(&'static str),
    #[error("IFC2X3 source refused: IFCRELDEFINESBYPROPERTIES #{relation} links {child_kind} #{child} to {set_kind} #{set}; only single-wall/proxy text property sets are certified as source evidence")]
    Ifc2x3PropertyScope {
        relation: usize,
        child: usize,
        child_kind: String,
        set: usize,
        set_kind: String,
    },
    #[error("IFC4 resource limit exceeded")]
    ResourceLimit,
}
type R<T> = Result<T, Ifc4Error>;

/// Part 21 schema proven by the parsed FILE_SCHEMA record, not a caller hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum IfcSourceSchema {
    #[serde(rename = "IFC4")]
    Ifc4,
    #[serde(rename = "IFC2X3")]
    Ifc2x3,
}
impl IfcSourceSchema {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ifc4 => "IFC4",
            Self::Ifc2x3 => "IFC2X3",
        }
    }
    pub fn identity_namespace(self) -> &'static str {
        match self {
            Self::Ifc4 => "ifc4",
            Self::Ifc2x3 => "ifc2x3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ifc4SpatialKind {
    Site,
    Building,
    Storey,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ifc4ElementClass {
    Wall,
    Slab,
    Roof,
    BuildingElementProxy,
    Column,
    Beam,
    CurtainWall,
    Door,
    Window,
    Footing,
    Stair,
    StairFlight,
    Railing,
    Member,
    Plate,
    BuildingElementPart,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ifc4GeometryKind {
    FacetedBrep,
    ExtrudedCircle,
    ExtrudedRectangle,
    ExtrudedProfile,
    Sphere,
    AdvancedBrep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Project {
    pub id: String,
    pub uuid: String,
    pub name: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Spatial {
    pub id: String,
    pub uuid: String,
    pub name: String,
    pub parent_id: String,
    pub aggregation_uuid: String,
    pub kind: Ifc4SpatialKind,
    pub world_frame: Plane,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Material {
    pub id: String,
    pub name: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4MaterialBinding {
    pub material_id: String,
    pub relation_uuid: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4QuantityRequest {
    pub set_uuid: String,
    pub relation_uuid: String,
    pub volume: bool,
    pub surface_area: bool,
}
fn required_nullable<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(d)
}
/// Explicit CAD presentation metadata, independent of spatial containment,
/// element class and physical material. The source layer ID is not an IFC
/// GlobalId, and it is not substituted for an absent IFC Identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Layer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub identifier: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Occurrence {
    pub body_id: BodyId,
    pub uuid: String,
    pub name: String,
    pub storey_id: String,
    /// The direct containment UUID is required for roots. For assembly leaves
    /// the assembly owns spatial containment and this legacy field is not emitted;
    /// cold read canonicalizes it to the actual aggregate relationship UUID.
    #[serde(default)]
    pub containment_uuid: String,
    pub class: Ifc4ElementClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predefined_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    #[serde(default)]
    pub layer: Option<Ifc4Layer>,
    #[serde(deserialize_with = "required_nullable")]
    pub material: Option<Ifc4MaterialBinding>,
    #[serde(deserialize_with = "required_nullable")]
    pub quantity: Option<Ifc4QuantityRequest>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Model {
    pub project: Ifc4Project,
    pub spatial: Vec<Ifc4Spatial>,
    pub materials: Vec<Ifc4Material>,
    pub occurrences: Vec<Ifc4Occurrence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assemblies: Vec<Ifc4Assembly>,
}
/// Explicit decomposed product. The semantic parent has no native BodyID:
/// its shape is the union of its independently authored child representations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Assembly {
    pub uuid: String,
    pub name: String,
    pub class: Ifc4ElementClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predefined_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    pub storey_id: String,
    pub world_frame: Plane,
    pub containment_uuid: String,
    pub aggregation_uuid: String,
    pub member_uuids: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ifc4OccurrenceReceipt {
    pub source_body_id: BodyId,
    pub global_id: String,
    pub product_row: usize,
    pub representation_row: usize,
    pub shape_representation_row: usize,
    pub geometry_kind: Ifc4GeometryKind,
    pub class: Ifc4ElementClass,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predefined_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregate_parent_uuid: Option<String>,
    pub storey_id: String,
    pub material_id: Option<String>,
    pub layer_id: Option<String>,
    pub layer_name: Option<String>,
    pub layer_identifier: Option<String>,
    pub world_frame: Plane,
    pub relative_frame: Plane,
    pub quantity_method: Option<&'static str>,
    pub volume_m3: Option<f64>,
    pub surface_area_m2: Option<f64>,
}
#[derive(Debug, Clone)]
pub struct Ifc4Export {
    pub text: String,
    pub occurrences: Vec<Ifc4OccurrenceReceipt>,
}

const ALPHABET: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
fn uuid_number(value: &str) -> R<u128> {
    if value.len() != 36 || !value.is_ascii() {
        return Err(Ifc4Error::Invalid("expected canonical UUID"));
    }
    let mut n = 0u128;
    for (i, c) in value.bytes().enumerate() {
        if [8, 13, 18, 23].contains(&i) {
            if c != b'-' {
                return Err(Ifc4Error::Invalid("expected canonical UUID"));
            }
            continue;
        }
        let x = (c as char)
            .to_digit(16)
            .ok_or(Ifc4Error::Invalid("expected canonical UUID"))?;
        n = (n << 4) | u128::from(x);
    }
    if n == 0 {
        return Err(Ifc4Error::Invalid("nil IFC object UUID"));
    }
    Ok(n)
}
fn encode_number(mut n: u128) -> String {
    let mut out = [b'0'; 22];
    for v in out.iter_mut().rev() {
        *v = ALPHABET[(n & 63) as usize];
        n >>= 6;
    }
    String::from_utf8(out.to_vec()).expect("IFC alphabet is ASCII")
}
/// Encode a persisted, non-nil canonical UUID network-byte-order value into
/// the fixed 22-character IFC GlobalId alphabet. Not standard Base64.
pub fn ifc_guid(uuid: &str) -> R<String> {
    Ok(encode_number(uuid_number(uuid)?))
}
fn register(ids: &mut BTreeSet<u128>, uuid: &str) -> R<()> {
    if !ids.insert(uuid_number(uuid)?) {
        return Err(Ifc4Error::Invalid(
            "duplicate IFC object or relationship UUID",
        ));
    }
    Ok(())
}
fn identifier(v: &str) -> R<()> {
    if v.is_empty()
        || v.len() > MAX_IDENTIFIER_BYTES
        || v.trim() != v
        || v.chars().any(char::is_control)
    {
        return Err(Ifc4Error::Invalid("invalid source identifier"));
    }
    Ok(())
}
fn entity_id(ids: &mut BTreeSet<String>, id: &str) -> R<()> {
    identifier(id)?;
    if !ids.insert(id.to_owned()) {
        return Err(Ifc4Error::Invalid("duplicate source identifier"));
    }
    Ok(())
}
fn components(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn cardinal(v: Vec3) -> bool {
    let c = components(v);
    c.iter().filter(|&&a| a == 0.).count() == 2 && c.iter().any(|&a| a.abs() == 1.)
}
fn exact_add(a: f64, b: f64) -> Option<f64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let z = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (z.is_finite() && small - (z - large) == 0.).then_some(z)
}
fn exact_sum(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(
        exact_add(a.x, b.x).ok_or(Ifc4Error::Unsupported("inexact relative placement"))?,
        exact_add(a.y, b.y).ok_or(Ifc4Error::Unsupported("inexact relative placement"))?,
        exact_add(a.z, b.z).ok_or(Ifc4Error::Unsupported("inexact relative placement"))?,
    ))
}
fn checked_frame(p: Plane) -> R<()> {
    RigidPlacement::try_from(p).map_err(|_| Ifc4Error::Invalid("invalid rigid placement"))?;
    if ![p.x_axis, p.y_axis, p.normal].into_iter().all(cardinal) {
        return Err(Ifc4Error::Unsupported(
            "requires exact signed cardinal IFC placement",
        ));
    }
    Ok(())
}
fn frame_mode(p: Plane, workbench: bool) -> R<()> {
    if workbench {
        RigidPlacement::try_from(p)
            .map(|_| ())
            .map_err(|_| Ifc4Error::Invalid("invalid rigid placement"))
    } else {
        checked_frame(p)
    }
}
fn relative_mode(parent: Plane, child: Plane, workbench: bool) -> R<Plane> {
    if !workbench {
        return relative(parent, child);
    }
    frame_mode(parent, true)?;
    frame_mode(child, true)?;
    let inverse = |v: Vec3| {
        Vec3::new(
            v.dot(parent.x_axis),
            v.dot(parent.y_axis),
            v.dot(parent.normal),
        )
    };
    let p = Plane {
        origin: inverse(child.origin - parent.origin),
        x_axis: inverse(child.x_axis),
        y_axis: inverse(child.y_axis),
        normal: inverse(child.normal),
    };
    frame_mode(p, true)?;
    Ok(p)
}
fn relative(parent: Plane, child: Plane) -> R<Plane> {
    checked_frame(parent)?;
    checked_frame(child)?;
    let inverse = |v: Vec3| {
        Vec3::new(
            v.dot(parent.x_axis),
            v.dot(parent.y_axis),
            v.dot(parent.normal),
        )
    };
    let d = exact_sum(child.origin, -parent.origin)?;
    let result = Plane {
        origin: inverse(d),
        x_axis: inverse(child.x_axis),
        y_axis: inverse(child.y_axis),
        normal: inverse(child.normal),
    };
    checked_frame(result)?;
    let forward = |v: Vec3| parent.x_axis * v.x + parent.y_axis * v.y + parent.normal * v.z;
    if exact_sum(parent.origin, forward(result.origin))? != child.origin
        || forward(result.x_axis) != child.x_axis
        || forward(result.y_axis) != child.y_axis
        || forward(result.normal) != child.normal
    {
        return Err(Ifc4Error::Unsupported(
            "IFC placement does not exactly recompose",
        ));
    }
    Ok(result)
}
fn vector(v: Vec3) -> R<String> {
    Ok(format!("({},{},{})", real(v.x)?, real(v.y)?, real(v.z)?))
}
fn axis(w: &mut Spf, p: Plane, workbench: bool) -> R<Ref> {
    frame_mode(p, workbench)?;
    let x = w.entity("IFCCARTESIANPOINT", vector(p.origin)?)?;
    let n = w.entity("IFCDIRECTION", vector(p.normal)?)?;
    let u = w.entity("IFCDIRECTION", vector(p.x_axis)?)?;
    w.entity("IFCAXIS2PLACEMENT3D", format!("{x},{n},{u}"))
}
fn place(w: &mut Spf, parent: Option<Ref>, p: Plane, workbench: bool) -> R<Ref> {
    let at = axis(w, p, workbench)?;
    w.entity(
        "IFCLOCALPLACEMENT",
        format!(
            "{},{at}",
            parent.map(|x| x.to_string()).unwrap_or("$".to_owned())
        ),
    )
}
fn guid_literal(uuid: &str) -> R<String> {
    string(&ifc_guid(uuid)?)
}
fn relationship(
    w: &mut Spf,
    keyword: &'static str,
    uuid: &str,
    left: Ref,
    right: Ref,
    related_first: bool,
) -> R<()> {
    let args = if related_first {
        format!("{},$,$,$,({left}),{right}", guid_literal(uuid)?)
    } else {
        format!("{},$,$,$,{left},({right})", guid_literal(uuid)?)
    };
    w.entity(keyword, args)?;
    Ok(())
}
fn spatial_rank(k: Ifc4SpatialKind) -> u8 {
    match k {
        Ifc4SpatialKind::Site => 0,
        Ifc4SpatialKind::Building => 1,
        Ifc4SpatialKind::Storey => 2,
    }
}
fn spatial_keyword(k: Ifc4SpatialKind) -> (&'static str, &'static str) {
    match k {
        Ifc4SpatialKind::Site => ("IFCSITE", "$,$,$,$,$"),
        Ifc4SpatialKind::Building => ("IFCBUILDING", "$,$,$"),
        Ifc4SpatialKind::Storey => ("IFCBUILDINGSTOREY", "$"),
    }
}
fn element_keyword(k: Ifc4ElementClass) -> &'static str {
    match k {
        Ifc4ElementClass::Wall => "IFCWALL",
        Ifc4ElementClass::Slab => "IFCSLAB",
        Ifc4ElementClass::Roof => "IFCROOF",
        Ifc4ElementClass::BuildingElementProxy => "IFCBUILDINGELEMENTPROXY",
        Ifc4ElementClass::Column => "IFCCOLUMN",
        Ifc4ElementClass::Beam => "IFCBEAM",
        Ifc4ElementClass::CurtainWall => "IFCCURTAINWALL",
        Ifc4ElementClass::Door => "IFCDOOR",
        Ifc4ElementClass::Window => "IFCWINDOW",
        Ifc4ElementClass::Footing => "IFCFOOTING",
        Ifc4ElementClass::Stair => "IFCSTAIR",
        Ifc4ElementClass::StairFlight => "IFCSTAIRFLIGHT",
        Ifc4ElementClass::Railing => "IFCRAILING",
        Ifc4ElementClass::Member => "IFCMEMBER",
        Ifc4ElementClass::Plate => "IFCPLATE",
        Ifc4ElementClass::BuildingElementPart => "IFCBUILDINGELEMENTPART",
    }
}

/// Export exactly the explicitly selected, uniquely named source occurrences.
/// IFC4 schema subset, not a claim of complete BIM or a particular MVD.
/// The input bodies and their local topology are never mutated.
pub fn write_ifc4(model: &Ifc4Model, bodies: &[&BrepBodyV2]) -> R<Ifc4Export> {
    write_ifc4_profile(model, bodies, false, false, &[], &[], None, None)
}
/// Explicit optional bounded cardinal polyhedral profile. This certifies the
/// existing true polygon faces (at least three incident faces per vertex)
/// by an exact rank-cell material proof; no geometry is retopologized.
/// The ordinary conservative `write_ifc4` profile is unchanged.
pub fn write_ifc4_with_cardinal_facets(model: &Ifc4Model, bodies: &[&BrepBodyV2]) -> R<Ifc4Export> {
    write_ifc4_profile(model, bodies, true, false, &[], &[], None, None)
}
pub fn write_ifc4_with_advanced(model: &Ifc4Model, bodies: &[&BrepBodyV2]) -> R<Ifc4Export> {
    write_ifc4_profile(model, bodies, false, true, &[], &[], None, None)
}
/// Explicit gross host + separate void geometry. The host is not pre-cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ifc4OpeningType {
    Opening,
    NotDefined,
}
pub struct Ifc4Opening<'a> {
    pub host_body_id: BodyId,
    pub predefined_type: Ifc4OpeningType,
    pub uuid: String,
    pub name: String,
    pub relation_uuid: String,
    pub body: &'a BrepBodyV2,
}
pub fn write_ifc4_with_openings(
    model: &Ifc4Model,
    bodies: &[&BrepBodyV2],
    openings: &[Ifc4Opening<'_>],
) -> R<Ifc4Export> {
    write_ifc4_profile(model, bodies, false, false, openings, &[], None, None)
}
/// Explicit source-authored per-occurrence exchange profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ifc4OccurrenceProfile {
    StrictDefault,
    CardinalFacets,
    /// Exact planar native face loops, including non-cardinal planes and holes.
    PlanarFacets,
    AnalyticSweep,
    AdvancedBrep,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4ProfileBinding {
    pub body_id: BodyId,
    pub profile: Ifc4OccurrenceProfile,
}
pub fn write_ifc4_mixed(
    model: &Ifc4Model,
    bodies: &[&BrepBodyV2],
    profiles: &[Ifc4ProfileBinding],
    openings: &[Ifc4Opening<'_>],
) -> R<Ifc4Export> {
    write_ifc4_mixed_with_fills(model, bodies, profiles, openings, &[])
}

/// Explicit filling occurrence bound to a real authored opening, not inferred from proximity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4Filling {
    pub opening_uuid: String,
    pub filling_body_id: BodyId,
    pub relation_uuid: String,
}
pub fn write_ifc4_mixed_with_fills(
    model: &Ifc4Model,
    bodies: &[&BrepBodyV2],
    profiles: &[Ifc4ProfileBinding],
    openings: &[Ifc4Opening<'_>],
    fills: &[Ifc4Filling],
) -> R<Ifc4Export> {
    if profiles.len() != model.occurrences.len() {
        return Err(Ifc4Error::Invalid(
            "profile inventory must match exact authored occurrences",
        ));
    }
    let map = profiles
        .iter()
        .map(|p| (p.body_id.clone(), p.profile))
        .collect::<BTreeMap<_, _>>();
    if map.len() != profiles.len()
        || model
            .occurrences
            .iter()
            .any(|p| !map.contains_key(&p.body_id))
    {
        return Err(Ifc4Error::Invalid(
            "missing or duplicate source profile binding",
        ));
    }
    write_ifc4_profile(
        model,
        bodies,
        false,
        false,
        openings,
        fills,
        Some(&map),
        None,
    )
}
#[derive(Debug, Clone)]
pub(super) struct WorkbenchGroup {
    pub uuid: String,
    pub name: String,
    pub relation_uuid: String,
    pub members: Vec<BodyId>,
}
#[derive(Debug, Clone)]
pub(super) struct WorkbenchAnnotation {
    pub occurrence: Ifc4Occurrence,
    pub curve: tomo_nurbs::brep::v2::Curve3D,
}
fn write_ifc4_profile(
    model: &Ifc4Model,
    bodies: &[&BrepBodyV2],
    cardinal: bool,
    advanced: bool,
    openings: &[Ifc4Opening<'_>],
    fills: &[Ifc4Filling],
    explicit_profiles: Option<&BTreeMap<BodyId, Ifc4OccurrenceProfile>>,
    workbench_state: Option<(&[WorkbenchGroup], u32, &[WorkbenchAnnotation])>,
) -> R<Ifc4Export> {
    if bodies
        .iter()
        .any(|b| tomo_nurbs::brep::v2::native_subd::candidate(b))
        || openings
            .iter()
            .any(|o| tomo_nurbs::brep::v2::native_subd::candidate(o.body))
    {
        return Err(Ifc4Error::Invalid(
            "Convert native SubD limit geometry to NURBS before IFC B-Rep export",
        ));
    }
    let workbench = workbench_state.is_some();
    let engineering_frames=workbench || explicit_profiles.is_some_and(|p|p.values().any(|v|matches!(v,Ifc4OccurrenceProfile::PlanarFacets|Ifc4OccurrenceProfile::AnalyticSweep)));
    let annotations = workbench_state.map(|(_, _, a)| a).unwrap_or(&[]);
    if model.spatial.is_empty()
        || (model.occurrences.is_empty() && annotations.is_empty())
        || model.spatial.len() > MAX_OBJECTS
        || model.occurrences.len() + annotations.len() + model.assemblies.len() > MAX_OBJECTS
        || model.materials.len() > MAX_OBJECTS
        || bodies.len() > MAX_OBJECTS
    {
        return Err(Ifc4Error::ResourceLimit);
    }
    let occurrence_by_body = model
        .occurrences
        .iter()
        .map(|p| (p.body_id.0.as_str(), p))
        .collect::<BTreeMap<_, _>>();
    let annotation_ids = annotations
        .iter()
        .map(|a| a.occurrence.body_id.0.as_str())
        .collect::<BTreeSet<_>>();
    let mut uuids = BTreeSet::new();
    let mut ids = BTreeSet::new();
    entity_id(&mut ids, &model.project.id)?;
    register(&mut uuids, &model.project.uuid)?;
    string(&model.project.name)?;
    let mut spatial = BTreeMap::new();
    for p in &model.spatial {
        entity_id(&mut ids, &p.id)?;
        register(&mut uuids, &p.uuid)?;
        register(&mut uuids, &p.aggregation_uuid)?;
        string(&p.name)?;
        frame_mode(p.world_frame, engineering_frames)?;
        spatial.insert(p.id.as_str(), p);
    }
    for p in &model.spatial {
        if p.kind == Ifc4SpatialKind::Site {
            if p.parent_id != model.project.id {
                return Err(Ifc4Error::Invalid("site parent is not project"));
            }
        } else {
            let parent = spatial
                .get(p.parent_id.as_str())
                .ok_or(Ifc4Error::Invalid("missing spatial parent"))?;
            if spatial_rank(parent.kind) + 1 != spatial_rank(p.kind) {
                return Err(Ifc4Error::Invalid("incorrect spatial hierarchy"));
            }
            relative_mode(parent.world_frame, p.world_frame, engineering_frames)?;
        }
    }
    let mut mats = BTreeMap::new();
    for m in &model.materials {
        entity_id(&mut ids, &m.id)?;
        string(&m.name)?;
        mats.insert(m.id.as_str(), m);
    }
    let mut live = BTreeMap::new();
    for &b in bodies {
        if live.insert(b.id.0.as_str(), b).is_some() {
            return Err(Ifc4Error::Invalid("duplicate source body"));
        }
    }
    // A decomposed semantic parent owns the containment relationship, while
    // only its leaves own actual native geometry. Membership is explicit and
    // exclusive; a leaf cannot be counted twice or contained separately.
    let by_uuid = model.occurrences.iter()
        .map(|p| (p.uuid.as_str(), p)).collect::<BTreeMap<_, _>>();
    let mut member_parent = BTreeMap::<&str, &Ifc4Assembly>::new();
    for a in &model.assemblies {
        if !assembly_class_allowed(a.class) || a.member_uuids.is_empty() {
            return Err(Ifc4Error::Invalid("invalid or empty IFC assembly"));
        }
        register(&mut uuids, &a.uuid)?;
        register(&mut uuids, &a.containment_uuid)?;
        register(&mut uuids, &a.aggregation_uuid)?;
        string(&a.name)?;
        validate_predefined_type(a.class, a.predefined_type.as_deref(), a.object_type.as_deref())?;
        let storey = spatial.get(a.storey_id.as_str())
            .filter(|s| s.kind == Ifc4SpatialKind::Storey)
            .ok_or(Ifc4Error::Invalid("invalid assembly storey"))?;
        relative_mode(storey.world_frame, a.world_frame, engineering_frames)?;
        for member in &a.member_uuids {
            let leaf = by_uuid.get(member.as_str()).ok_or(Ifc4Error::Invalid("unknown IFC assembly member"))?;
            if !assembly_member_allowed(a.class, leaf.class, leaf.predefined_type.as_deref())
                || leaf.storey_id != a.storey_id
                || !live.contains_key(leaf.body_id.0.as_str())
                || member_parent.insert(member.as_str(), a).is_some()
            {
                return Err(Ifc4Error::Invalid("invalid or multiply owned IFC assembly member"));
            }
        }
    }
    let mut selected = BTreeSet::new();
    let mut used_materials = BTreeSet::new();
    let mut layers = BTreeMap::<&str, &Ifc4Layer>::new();
    let mut layer_names = BTreeSet::new();
    let mut layer_identifiers = BTreeSet::new();
    for p in model
        .occurrences
        .iter()
        .chain(annotations.iter().map(|a| &a.occurrence))
    {
        entity_id(&mut ids, &p.body_id.0)?;
        register(&mut uuids, &p.uuid)?;
        if !member_parent.contains_key(p.uuid.as_str()) {
            register(&mut uuids, &p.containment_uuid)?;
        }
        validate_predefined_type(p.class, p.predefined_type.as_deref(), p.object_type.as_deref())?;
        string(&p.name)?;
        let b = live.get(p.body_id.0.as_str());
        if b.is_none() && !annotation_ids.contains(p.body_id.0.as_str()) {
            return Err(Ifc4Error::Invalid("unknown occurrence body"));
        }
        let parent = spatial
            .get(p.storey_id.as_str())
            .ok_or(Ifc4Error::Invalid("missing occurrence storey"))?;
        if parent.kind != Ifc4SpatialKind::Storey {
            return Err(Ifc4Error::Invalid("occurrence parent is not storey"));
        }
        if let Some(b) = b {
            let frame = member_parent.get(p.uuid.as_str()).map_or(parent.world_frame, |a| a.world_frame);
            relative_mode(frame, b.placement.frame(), engineering_frames)?;
            selected.insert(p.body_id.0.as_str());
        }
        if let Some(m) = &p.material {
            register(&mut uuids, &m.relation_uuid)?;
            if !mats.contains_key(m.material_id.as_str()) {
                return Err(Ifc4Error::Invalid("unknown physical material"));
            }
            used_materials.insert(m.material_id.as_str());
        }
        if let Some(layer) = &p.layer {
            identifier(&layer.id)?;
            string(&layer.name)?;
            if let Some(v) = &layer.identifier {
                string(v)?;
            }
            if let Some(previous) = layers.get(layer.id.as_str()) {
                if *previous != layer {
                    return Err(Ifc4Error::Invalid(
                        "conflicting presentation layer metadata",
                    ));
                }
            } else {
                entity_id(&mut ids, &layer.id)?;
                if !layer_names.insert(layer.name.as_str())
                    || layer
                        .identifier
                        .as_ref()
                        .is_some_and(|v| !layer_identifiers.insert(v.as_str()))
                {
                    return Err(Ifc4Error::Invalid("ambiguous presentation layer identity"));
                }
                layers.insert(layer.id.as_str(), layer);
            }
        }
        if let Some(q) = &p.quantity {
            register(&mut uuids, &q.set_uuid)?;
            register(&mut uuids, &q.relation_uuid)?;
            if !q.volume && !q.surface_area {
                return Err(Ifc4Error::Invalid("empty quantity request"));
            }
        }
    }
    if selected.len() != live.len() {
        return Err(Ifc4Error::Invalid("body selection must be bijective"));
    }
    if used_materials.len() != mats.len() {
        return Err(Ifc4Error::Invalid("unbound physical material"));
    }
    let mut host_openings = BTreeMap::<&str, (BrepBodyV2, f64, Vec<&BrepBodyV2>, Vec<f64>)>::new();
    let mut net_hosts = BTreeMap::new();
    let mut openings_by_uuid = BTreeMap::new();
    for o in openings {
        entity_id(&mut ids, &o.body.id.0)?;
        register(&mut uuids, &o.uuid)?;
        openings_by_uuid.insert(o.uuid.as_str(), o);
        register(&mut uuids, &o.relation_uuid)?;
        string(&o.name)?;
        let host = live
            .get(o.host_body_id.0.as_str())
            .ok_or(Ifc4Error::Invalid("unknown opening host"))?;
        let spec = occurrence_by_body
            .get(o.host_body_id.0.as_str())
            .ok_or(Ifc4Error::Invalid("unknown opening host occurrence"))?;
        if !matches!(spec.class, Ifc4ElementClass::Wall | Ifc4ElementClass::Slab) {
            return Err(Ifc4Error::Unsupported(
                "opening host class or gross quantity ambiguity",
            ));
        }
        let (net, gross, removed, _) = import::certify_opening(host, o.body)?;
        let row = host_openings
            .entry(o.host_body_id.0.as_str())
            .or_insert_with(|| (net, gross, Vec::new(), Vec::new()));
        row.2.push(o.body);
        row.3.push(removed);
    }
    for (id, (single, gross, tools, removed)) in host_openings {
        let net = if tools.len() == 1 {
            single
        } else {
            import::combine_opening_cuts(live[id], &tools, gross, &removed)?.0
        };
        net_hosts.insert(id, net);
    }
    let mut fill_by_opening = BTreeMap::new();
    let mut filling_bodies = BTreeSet::new();
    for f in fills {
        register(&mut uuids, &f.relation_uuid)?;
        let opening = openings_by_uuid
            .get(f.opening_uuid.as_str())
            .ok_or(Ifc4Error::Invalid("unknown filling opening"))?;
        let fill = occurrence_by_body
            .get(f.filling_body_id.0.as_str())
            .ok_or(Ifc4Error::Invalid("unknown filling occurrence"))?;
        let host = occurrence_by_body
            .get(opening.host_body_id.0.as_str())
            .ok_or(Ifc4Error::Invalid("unknown filling host"))?;
        if !matches!(
            fill.class,
            Ifc4ElementClass::Door | Ifc4ElementClass::Window
        ) || fill.storey_id != host.storey_id
            || !filling_bodies.insert(&f.filling_body_id)
            || fill_by_opening.insert(f.opening_uuid.as_str(), f).is_some()
        {
            return Err(Ifc4Error::Invalid(
                "filling must be one distinct door/window on the opening host storey",
            ));
        }
    }
    let mut w = Spf::new();
    let wcs = axis(&mut w, Plane::xy(), engineering_frames)?;
    let ctx = w.entity(
        "IFCGEOMETRICREPRESENTATIONCONTEXT",
        format!("$,'Model',3,1.E-9,{wcs},$"),
    )?;
    let units = [
        w.entity("IFCSIUNIT", "*,.LENGTHUNIT.,$,.METRE.")?,
        w.entity("IFCSIUNIT", "*,.AREAUNIT.,$,.SQUARE_METRE.")?,
        w.entity("IFCSIUNIT", "*,.VOLUMEUNIT.,$,.CUBIC_METRE.")?,
        w.entity("IFCSIUNIT", "*,.PLANEANGLEUNIT.,$,.RADIAN.")?,
    ];
    let units = w.entity("IFCUNITASSIGNMENT", reference_list(&units))?;
    // IFC geometry uses metre SI units. Preserve the authored CAD display unit
    // as a human-readable project description, never as a second geometry scale.
    let cad_units = workbench_state
        .map(|(_, u, _)| {
            string(&format!(
                "TOMO3D CAD display unit: {u}; IFC dimensions in metres"
            ))
        })
        .transpose()?
        .unwrap_or_else(|| "$".into());
    let root = w.entity(
        "IFCPROJECT",
        format!(
            "{},$,{},{},{},{},{},({ctx}),{units}",
            guid_literal(&model.project.uuid)?,
            string(&model.project.name)?,
            cad_units,
            "$",
            "$",
            "$"
        ),
    )?;
    let mut parents = BTreeMap::<&str, (Ref, Ref, Plane)>::new();
    let mut order = model.spatial.iter().collect::<Vec<_>>();
    order.sort_by_key(|x| (spatial_rank(x.kind), x.id.as_str()));
    for p in order {
        let (parent_entity, parent_location, frame) = if p.kind == Ifc4SpatialKind::Site {
            (root, None, Plane::xy())
        } else {
            let &(entity, placement, frame) = parents
                .get(p.parent_id.as_str())
                .ok_or(Ifc4Error::Invalid("missing parent order"))?;
            (entity, Some(placement), frame)
        };
        let loc = place(
            &mut w,
            parent_location,
            relative_mode(frame, p.world_frame, engineering_frames)?,
            engineering_frames,
        )?;
        let (key, tail) = spatial_keyword(p.kind);
        let entity = w.entity(
            key,
            format!(
                "{},$,{},{},$,{loc},$,$,.ELEMENT.,{tail}",
                guid_literal(&p.uuid)?,
                string(&p.name)?,
                "$"
            ),
        )?;
        relationship(
            &mut w,
            "IFCRELAGGREGATES",
            &p.aggregation_uuid,
            parent_entity,
            entity,
            false,
        )?;
        parents.insert(p.id.as_str(), (entity, loc, p.world_frame));
    }
    let mut material_rows = BTreeMap::new();
    for (&id, m) in &mats {
        material_rows.insert(
            id,
            w.entity("IFCMATERIAL", format!("{},$,$", string(&m.name)?))?,
        );
    }
    let mut assembly_rows = BTreeMap::new();
    let mut assembly_order = model.assemblies.iter().collect::<Vec<_>>();
    assembly_order.sort_by_key(|a| a.uuid.as_str());
    for a in &assembly_order {
        let (storey, loc, frame) = parents[a.storey_id.as_str()];
        let placement = place(&mut w, Some(loc), relative_mode(frame, a.world_frame, engineering_frames)?, engineering_frames)?;
        let product = w.entity(
            element_keyword(a.class),
            format!("{},$,{},{},{},{placement},$,$,.{}.",
                guid_literal(&a.uuid)?, string(&a.name)?, "$",
                a.object_type.as_deref().map(string).transpose()?.unwrap_or_else(|| "$".into()),
                a.predefined_type.as_deref().unwrap_or("NOTDEFINED")),
        )?;
        relationship(&mut w, "IFCRELCONTAINEDINSPATIALSTRUCTURE", &a.containment_uuid, product, storey, true)?;
        assembly_rows.insert(a.uuid.as_str(), (product, placement, a.world_frame));
    }
    let mut occurrences = Vec::new();
    let mut product_rows = BTreeMap::new();
    let mut member_rows = BTreeMap::new();
    let mut layer_items = BTreeMap::<&str, Vec<Ref>>::new();
    let mut order = model.occurrences.iter().collect::<Vec<_>>();
    order.sort_by_key(|p| p.body_id.0.as_str());
    for p in order {
        let body = live[p.body_id.0.as_str()];
        let assembly = member_parent.get(p.uuid.as_str());
        let (parent, loc, frame) = assembly.map_or(parents[p.storey_id.as_str()], |a| assembly_rows[a.uuid.as_str()]);
        let relative_frame = relative_mode(frame, body.placement.frame(), engineering_frames)?;
        let placement = place(&mut w, Some(loc), relative_frame, engineering_frames)?;
        let profile = explicit_profiles
            .map(|m| m[&p.body_id])
            .unwrap_or(if advanced {
                Ifc4OccurrenceProfile::AdvancedBrep
            } else if cardinal {
                Ifc4OccurrenceProfile::CardinalFacets
            } else {
                Ifc4OccurrenceProfile::StrictDefault
            });
        let (representation, shape_representation, geometry_kind) =
            if workbench && geometry::sphere_radius(body).is_some() {
                geometry::emit_sphere(&mut w, body, ctx)?
            } else if workbench && geometry::workbench_facets(body).is_ok() {
                geometry::emit_workbench_facets(&mut w, body, ctx)?
            } else {
                match profile {
                    Ifc4OccurrenceProfile::AdvancedBrep => advanced::emit_body(&mut w, body, ctx)?,
                    Ifc4OccurrenceProfile::CardinalFacets => {
                        geometry::emit_body_profile(&mut w, body, ctx, true)?
                    }
                    Ifc4OccurrenceProfile::PlanarFacets => {
                        geometry::emit_workbench_facets(&mut w, body, ctx)?
                    }
                    Ifc4OccurrenceProfile::AnalyticSweep => analytic_sweep::emit_body(&mut w, body, ctx)?,
                    Ifc4OccurrenceProfile::StrictDefault => geometry::emit_body(&mut w, body, ctx)?,
                }
            };
        let gid = ifc_guid(&p.uuid)?;
        let kind = p.predefined_type.as_deref().unwrap_or("NOTDEFINED");
        let tail = match p.class {
            Ifc4ElementClass::Door | Ifc4ElementClass::Window => format!("$,$,.{kind}.,.NOTDEFINED.,$"),
            Ifc4ElementClass::StairFlight => format!("$,$,$,$,.{kind}."),
            _ => format!(".{kind}."),
        };
        let product = w.entity(
            element_keyword(p.class),
            format!(
                "{},$,{},{},{},{placement},{representation},$,{tail}",
                string(&gid)?,
                string(&p.name)?,
                "$",
                p.object_type.as_deref().map(string).transpose()?.unwrap_or_else(|| "$".into()),
            ),
        )?;
        if assembly.is_none() {
            relationship(
                &mut w,
                "IFCRELCONTAINEDINSPATIALSTRUCTURE",
                &p.containment_uuid,
                product,
                parent,
                true,
            )?;
        } else {
            member_rows.insert(p.uuid.as_str(), product);
        }
        if let Some(m) = &p.material {
            relationship(
                &mut w,
                "IFCRELASSOCIATESMATERIAL",
                &m.relation_uuid,
                product,
                material_rows[m.material_id.as_str()],
                true,
            )?;
        }
        let mut volume_m3 = None;
        let mut surface_area_m2 = None;
        if let Some(q) = &p.quantity {
            let mut local = net_hosts.get(p.body_id.0.as_str()).unwrap_or(body).clone();
            local.placement = RigidPlacement::try_from(Plane::xy())
                .map_err(|_| Ifc4Error::Invalid("identity placement"))?;
            let mut quantities = Vec::new();
            if q.volume {
                let volume = tomo_nurbs::brep::v2::measure::volume_centroid(&local, 1e-9)
                    .map_err(|_| {
                        Ifc4Error::Unsupported(
                            "requested local analytic material volume unavailable",
                        )
                    })?
                    .volume;
                if !volume.is_finite() || volume <= 0. {
                    return Err(Ifc4Error::Unsupported("unverified material volume"));
                }
                quantities.push(w.entity(
                    "IFCQUANTITYVOLUME",
                    format!("'MaterialVolume',$,$,{},$", real(volume)?),
                )?);
                volume_m3 = Some(volume);
            }
            if q.surface_area {
                let area = measure(&local)
                    .map_err(|_| {
                        Ifc4Error::Unsupported(
                            "requested local analytic scalar boundary area unavailable",
                        )
                    })?
                    .area;
                if !area.is_finite() || area <= 0. {
                    return Err(Ifc4Error::Unsupported("unverified boundary area"));
                }
                quantities.push(w.entity(
                    "IFCQUANTITYAREA",
                    format!("'BoundaryArea',$,$,{},$", real(area)?),
                )?);
                surface_area_m2 = Some(area);
            }
            let qset = w.entity(
                "IFCELEMENTQUANTITY",
                format!(
                    "{},$,'TOMO3D_GeometryCertificate',$,'Certified local analytic BRep',{}",
                    guid_literal(&q.set_uuid)?,
                    reference_list(&quantities)
                ),
            )?;
            relationship(
                &mut w,
                "IFCRELDEFINESBYPROPERTIES",
                &q.relation_uuid,
                product,
                qset,
                true,
            )?;
        }
        if let Some(layer) = &p.layer {
            layer_items
                .entry(layer.id.as_str())
                .or_default()
                .push(shape_representation);
        }
        product_rows.insert(
            p.body_id.0.as_str(),
            (product, placement, body.placement.frame()),
        );
        occurrences.push(Ifc4OccurrenceReceipt {
            source_body_id: p.body_id.clone(),
            global_id: gid,
            product_row: product.row(),
            representation_row: representation.row(),
            shape_representation_row: shape_representation.row(),
            geometry_kind,
            class: p.class,
            predefined_type: p.predefined_type.clone(),
            object_type: p.object_type.clone(),
            aggregate_parent_uuid: assembly.map(|a| a.uuid.clone()),
            storey_id: p.storey_id.clone(),
            material_id: p.material.as_ref().map(|m| m.material_id.clone()),
            layer_id: p.layer.as_ref().map(|m| m.id.clone()),
            layer_name: p.layer.as_ref().map(|m| m.name.clone()),
            layer_identifier: p.layer.as_ref().and_then(|m| m.identifier.clone()),
            world_frame: body.placement.frame(),
            relative_frame,
            quantity_method: p.quantity.as_ref().map(|_| "certified_local_analytic_brep"),
            volume_m3,
            surface_area_m2,
        });
    }
    for a in assembly_order {
        let parent = assembly_rows[a.uuid.as_str()].0;
        let members = a.member_uuids.iter()
            .map(|id| member_rows.get(id.as_str()).copied().ok_or(Ifc4Error::Invalid("missing emitted IFC assembly member")))
            .collect::<R<Vec<_>>>()?;
        w.entity("IFCRELAGGREGATES", format!("{},$,$,$,{parent},{}", guid_literal(&a.aggregation_uuid)?, reference_list(&members)))?;
    }
    for a in annotations {
        let p = &a.occurrence;
        let (parent, loc, frame) = parents[p.storey_id.as_str()];
        let placement = place(
            &mut w,
            Some(loc),
            relative_mode(frame, Plane::xy(), true)?,
            true,
        )?;
        let (representation, shape_representation) =
            curve_annotations::emit(&mut w, &a.curve, ctx)?;
        let product = w.entity(
            "IFCANNOTATION",
            format!(
                "{},$,{},$,$,{placement},{representation}",
                guid_literal(&p.uuid)?,
                string(&p.name)?
            ),
        )?;
        relationship(
            &mut w,
            "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            &p.containment_uuid,
            product,
            parent,
            true,
        )?;
        if let Some(m) = &p.material {
            relationship(
                &mut w,
                "IFCRELASSOCIATESMATERIAL",
                &m.relation_uuid,
                product,
                material_rows[m.material_id.as_str()],
                true,
            )?;
        }
        if let Some(layer) = &p.layer {
            layer_items
                .entry(layer.id.as_str())
                .or_default()
                .push(shape_representation);
        }
        product_rows.insert(p.body_id.0.as_str(), (product, placement, Plane::xy()));
    }
    for o in openings {
        let (host, host_place, host_frame) = product_rows[o.host_body_id.0.as_str()];
        let location = place(
            &mut w,
            Some(host_place),
            relative_mode(host_frame, o.body.placement.frame(), engineering_frames)?,
            engineering_frames,
        )?;
        let (rep, _, _) = geometry::emit_body(&mut w, o.body, ctx)?;
        let opening = w.entity(
            "IFCOPENINGELEMENT",
            format!(
                "{},$,{},{},$,{location},{rep},$,{}",
                guid_literal(&o.uuid)?,
                string(&o.name)?,
                "$",
                match o.predefined_type {
                    Ifc4OpeningType::Opening => ".OPENING.",
                    Ifc4OpeningType::NotDefined => ".NOTDEFINED.",
                }
            ),
        )?;
        w.entity(
            "IFCRELVOIDSELEMENT",
            format!("{},$,$,$,{host},{opening}", guid_literal(&o.relation_uuid)?),
        )?;
        if let Some(f) = fill_by_opening.get(o.uuid.as_str()) {
            let (product, _, _) = product_rows[f.filling_body_id.0.as_str()];
            w.entity(
                "IFCRELFILLSELEMENT",
                format!(
                    "{},$,$,$,{opening},{product}",
                    guid_literal(&f.relation_uuid)?
                ),
            )?;
        }
    }
    if let Some((groups, _, _)) = workbench_state {
        for g in groups {
            register(&mut uuids, &g.uuid)?;
            register(&mut uuids, &g.relation_uuid)?;
            let members = g
                .members
                .iter()
                .map(|id| {
                    product_rows
                        .get(id.0.as_str())
                        .map(|(r, _, _)| *r)
                        .ok_or(Ifc4Error::Invalid("unknown IFC group member"))
                })
                .collect::<R<Vec<_>>>()?;
            if members.is_empty() {
                continue;
            }
            let row = w.entity(
                "IFCGROUP",
                format!("{},$,{},$,$", guid_literal(&g.uuid)?, string(&g.name)?),
            )?;
            w.entity(
                "IFCRELASSIGNSTOGROUP",
                format!(
                    "{},$,$,$,{},$,{row}",
                    guid_literal(&g.relation_uuid)?,
                    reference_list(&members)
                ),
            )?;
        }
    }
    // IfcPresentationLayerAssignment.AssignedItems accepts geometric
    // shape representations, not IfcProductDefinitionShape or products.
    // Emit one nonempty set per consistent authored layer identity.
    for (id, items) in layer_items {
        let layer = layers[id];
        let identifier = layer
            .identifier
            .as_deref()
            .map(string)
            .transpose()?
            .unwrap_or_else(|| "$".into());
        w.entity(
            "IFCPRESENTATIONLAYERASSIGNMENT",
            format!(
                "{},$,{},{}",
                string(&layer.name)?,
                reference_list(&items),
                identifier
            ),
        )?;
    }
    Ok(Ifc4Export {
        text: w.finish(),
        occurrences,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod h1_semantic_tests;
