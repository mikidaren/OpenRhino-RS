//! Pure Rust native 3DM geometry reader (wide-chunk archives 50, 60, 70, 80).
//!
//! Returns standalone clamped NURBS curves/surfaces, certified planar B-Reps
//! and naturally trimmed regular bilinear sheets. Certified bodies are editable;
//! their native face supports, directed UV trims and edge parameters are also
//! retained. Spatial control points are in metres; knot vectors, trim UVs and
//! parameters remain in their authored units. No mesh conversion or FFI.
//!
//! Basic materials, layers, groups and static definitions/occurrences can be
//! imported as a canonical session document without exploding blocks. Unsupported
//! geometry, linked blocks or textured materials refuse the entire read. This is
//! not a lossless native archive serializer; retain the original bytes for that.
//!
//! Wire references: McNeel openNURBS archive and model-class IO specifications.
//! Reference tests use sanitized native archives written and independently
//! reopened with McNeel rhino3dm 9.2.0; it is not a runtime dependency.
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2, KernelReplyV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    session_document::{
        DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2,
        DocumentGroupV2, DocumentIdV2, DocumentInstanceV2, DocumentLayerV2,
        DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2, DocumentObjectV2,
        DocumentOwnerV2, DocumentSourceOmissionV2,
    },
    BrepV2Error, Curve3D, Surface3D,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
type R<T> = Result<T, BrepV2Error>;

// Standard document record budget shared by strict read/write and exchange copy.
const MAX_DOCUMENT_OBJECT_RECORDS: usize = 65_536;

/// Strict native document I/O uses the same bounded archive size in the
/// reader, the self-verifying writer, and the local CLI file carrier.
pub const MAX_NATIVE_3DM_DOCUMENT_BYTES: usize = write_container::MAX_ARCHIVE_BYTES;
// Authored labels share this independent cumulative limit. Their individual
// user-string envelope, JSON and topology-label bounds remain unchanged.
const MAX_NATIVE_3DM_IDENTITY_BYTES: u64 = MAX_NATIVE_3DM_DOCUMENT_BYTES as u64 / 2;

#[path = "io_3dm_v2/archive_extrusion_view.rs"]
mod archive_extrusion_view;
#[path = "io_3dm_v2/archive_local_text_dot.rs"]
mod archive_local_text_dot;
pub use archive_local_text_dot::{ArchiveLocalTextDotNote, Native3dmTextDotReview};
#[path = "io_3dm_v2/archive_local_view.rs"]
mod archive_local_view;
#[path = "io_3dm_v2/prepare_reference_extrusion.rs"]
mod prepare_reference_extrusion;
#[path = "io_3dm_v2/prepare_reference_polygon_extrusion.rs"]
mod prepare_reference_polygon_extrusion;
pub use prepare_reference_polygon_extrusion::PreparedNative3dmReferencePolygonExtrusion;

pub use prepare_reference_extrusion::PreparedNative3dmReferenceExtrusion;

pub use archive_extrusion_view::ArchiveLocal3dmExtrusionView;

#[path = "io_3dm_v2/independent_selection.rs"]
mod independent_selection;
#[path = "io_3dm_v2/materialize_reference.rs"]
mod materialize_reference;
#[path = "io_3dm_v2/prepare_reference_line.rs"]
mod prepare_reference_line;
#[path = "io_3dm_v2/prepare_reference_surface.rs"]
mod prepare_reference_surface;
pub use independent_selection::{
    ArchiveLocalIndependentSelectionRequest, Native3dmIndependentSelection,
};
pub use materialize_reference::{
    ArchiveLocalMaterializedDomain, ArchiveLocalPolygonExtrusionSource,
    ArchiveLocalReferenceCarrier, ArchiveLocalReferenceCopyScope,
    MaterializedArchiveLocalReference,
};

pub use prepare_reference_surface::{
    ArchiveLocalReferenceSurfaceRequest, PreparedNative3dmReferenceSurface,
};

pub use prepare_reference_line::{
    ArchiveLocalReferenceLineRequest, ArchiveLocalReferencePolylineRequest,
    Native3dmReferenceLengthUnit, PreparedNative3dmReferenceLine,
    PreparedNative3dmReferencePolyline,
};

#[path = "io_3dm_v2/local_reference.rs"]
mod local_reference;
#[path = "io_3dm_v2/reference_source_index.rs"]
mod reference_source_index;

#[path = "io_3dm_v2/role_group_reference.rs"]
mod role_group_reference;
pub use role_group_reference::{
    prepare_archive_role_draft, prepare_archive_role_draft_with_approved_extrusion_profiles,
    prepare_archive_role_draft_with_approved_extrusions, ArchiveExactExtrusionApproval,
    ArchiveRoleDraftRequest, ExactExtrusionProfile, MaterializedArchiveRoleDraft,
    PreparedArchiveRoleDraft, RoleDraftMember, RoleDraftRow, RoleGroupPick, RoleMembers,
};

#[path = "io_3dm_v2/role_layer_binding.rs"]
mod role_layer_binding;
pub use role_layer_binding::{
    ArchiveLocalUnboundMember, ArchiveRoleLayerClaim, Native3dmRoleLayerEvidence,
    Native3dmRoleLayerMatch, Native3dmRoleObject, Native3dmRoleObjectKind,
};

#[path = "io_3dm_v2/metadata_inventory.rs"]
mod metadata_inventory;
#[path = "io_3dm_v2/table_coverage.rs"]
mod table_coverage;
pub use archive_local_view::{ArchiveLocal3dmGeometry, ArchiveLocal3dmView};

pub use local_reference::{
    open_native_3dm_local_reference, Native3dmLocalReference, Native3dmLocalReferenceOwner,
};
pub use metadata_inventory::{
    read_native_3dm_metadata, Native3dmMetadataInventory, Native3dmMetadataOmission,
    Native3dmTextDot, Native3dmUnitSettings,
};
pub use table_coverage::{
    inspect_native_3dm_reference_metadata, inspect_native_3dm_table_coverage,
    Native3dmCoverageRecord, Native3dmCoverageTable, Native3dmRecordCoverage,
    Native3dmTableCoverage,
};
#[path = "io_3dm_v2/standard_user_strings.rs"]
mod standard_user_strings;
pub use standard_user_strings::{
    read_native_3dm_standard_user_strings, Native3dmStandardUserStrings, Native3dmUserStringList,
    Native3dmUserStringOwner,
};

#[path = "io_3dm_v2/write_container.rs"]
mod write_container;
#[path = "io_3dm_v2/authored_identity.rs"]
mod authored_identity;
#[path = "io_3dm_v2/write_document.rs"]
mod write_document;
mod exchange_copy;
pub use exchange_copy::{write_native_3dm_exchange_copy,ExchangeCopyIdentity,ExchangeCopyResult};
#[path = "io_3dm_v2/write_geometry.rs"]
mod write_geometry;
#[path = "io_3dm_v2/write_spline_hints.rs"]
mod write_spline_hints;
pub use write_spline_hints::Native3dmSourceCurveHints;

/// Collect homogeneous pole values from validated, top-level native NURBS
/// curves in the original author's archive, not from replacement sources.
/// No source records are saved and no session/history is changed.
pub fn read_native_3dm_source_curve_hints(bytes: &[u8]) -> R<Native3dmSourceCurveHints> {
    Native3dmSourceCurveHints::from_archive(bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Native3dmWriteVersion {
    V7,
    V8,
}

/// Export the native-compatible, explicitly represented session document.
/// No object is emitted if its exact geometry or native document relations
/// cannot be represented. Model units are preserved; settings not modeled
/// by the session receive documented canonical defaults.
pub fn write_native_3dm_document(
    session: &KernelSessionV2,
    version: Native3dmWriteVersion,
) -> R<Vec<u8>> {
    write_native_3dm_document_impl(session, version, None)
}

/// Re-encode the canonical document, preserving the original homogeneous
/// pole numbers only where the supplied source's top-level curve still matches
/// the current object identity, units and complete control net bit-for-bit.
/// Edited curves use ordinary canonical encoding. No promise is made about
/// authored B-Rep parameters, surfaces, opaque properties, or archive bytes.
pub fn write_native_3dm_document_with_source_curves(
    session: &KernelSessionV2,
    version: Native3dmWriteVersion,
    source: &Native3dmSourceCurveHints,
) -> R<Vec<u8>> {
    write_native_3dm_document_impl(session, version, Some(source))
}

fn write_native_3dm_document_impl(
    session: &KernelSessionV2,
    version: Native3dmWriteVersion,
    source: Option<&Native3dmSourceCurveHints>,
) -> R<Vec<u8>> {
    use write_container::*;
    let mut plan = write_document::prepare(session)?.with_source_curves(source);
    let units = plan.unit_system();
    let metres_per_unit = brep_import::unit_scale(units)?;
    let version = match version {
        Native3dmWriteVersion::V7 => ArchiveVersion::V7,
        Native3dmWriteVersion::V8 => ArchiveVersion::V8,
    };
    plan.set_archive_version(version.number());
    let mut writer = ArchiveWriter::new(version, "TOMO3D", MAX_NATIVE_3DM_DOCUMENT_BYTES)?;
    writer.table(PROPERTIES_TABLE, |table| {
        table.short(OPENNURBS_VERSION, NATIVE_COMPAT_VERSION)
    })?;
    writer.table(SETTINGS_TABLE, |table| {
        table.long(UNITS_AND_TOLERANCES, |record| {
            record.raw(&102i32.to_le_bytes())?;
            record.raw(&units.to_le_bytes())?;
            record.raw(&(0.001f64 / metres_per_unit).to_le_bytes())?;
            record.raw(&(std::f64::consts::PI / 180.).to_le_bytes())?;
            record.raw(&0.01f64.to_le_bytes())?;
            record.raw(&0i32.to_le_bytes())?; // decimal distance display
            record.raw(&3i32.to_le_bytes())?; // decimal precision
            record.raw(&metres_per_unit.to_le_bytes())?;
            record.raw(&0u32.to_le_bytes()) // empty custom name (UTF-16 code units)
        })
    })?;
    for tag in [
        MATERIAL_TABLE,
        LAYER_TABLE,
        GROUP_TABLE,
        DEFINITION_TABLE,
        OBJECT_TABLE,
    ] {
        writer.table(tag, |table| plan.emit_table(tag, table))?;
    }
    let bytes = writer.finish()?;
    verify_encoded_native_document(session, &bytes)?;
    plan.verify_source_curves(&bytes)?;
    Ok(bytes)
}

fn verify_encoded_native_document(session: &KernelSessionV2, bytes: &[u8]) -> R<()> {
    let expected = session
        .document_graph()
        .ok_or_else(|| unsupported("export requires a native-compatible document graph"))?;
    let decoded = read_native_3dm(bytes)?;
    let (mut graph, entities) = map_native_document(&decoded)?;
    // The compatibility-only empty History table is required on the wire.
    // prepare() already refused any nonempty opaque table from the input.
    let [omission] = graph.source_omissions.as_slice() else {
        return Err(unsupported(
            "encoded document contains unrepresented native data",
        ));
    };
    if (omission.type_code, omission.byte_length) != (0x10000026, 12) {
        return Err(unsupported(
            "encoded document contains unrepresented native data",
        ));
    }
    graph.source_omissions = expected.source_omissions.clone();
    // Noncanonical live root handles use the digest-bound standard
    // ObjectAttributes identity written by this exporter. These authored
    // curves/points can round by a bounded unit conversion term just like
    // an authored B-Rep. Untouched canonical external curves remain strict.
    use crate::brep::v2::session_document::DocumentGeometryV2;
    let root_objects: BTreeMap<_, _> = expected
        .objects
        .iter()
        .filter_map(|object| match &object.geometry {
            DocumentGeometryV2::SessionEntity { id } => Some((id, &object.id)),
            _ => None,
        })
        .collect();
    let authored_alias = |id: &EntityIdV2| {
        root_objects
            .get(id)
            .and_then(|object| write_document::uuid(object).ok())
            .is_some_and(|raw| write_document::entity_text(raw) != id.0)
    };
    if graph != *expected
        || entities.len() != session.entities().count()
        || entities.iter().any(|e| match session.entity(&e.id()) {
            Some(source) if source==e=>false,
            Some(KernelEntityV2::Body{body:source})=>match e {
                KernelEntityV2::Body{body:readback}=>{
                    let authored = root_objects
                        .get(&e.id())
                        .and_then(|object| write_document::uuid(object).ok())
                        .is_some_and(|raw| authored_identity::requires_root_identity(source, raw));
                    !authored||!authored_identity::verified_world_baked_equivalent(source,readback)
                },
                _=>true,
            },
            Some(KernelEntityV2::Curve{curve,..}) if authored_alias(&e.id())=>match e{
                KernelEntityV2::Curve{curve:readback,..}=>!authored_identity::curves_near(curve,readback),
                _=>true,
            },
            Some(KernelEntityV2::Point{point,..}) if authored_alias(&e.id())=>match e{
                KernelEntityV2::Point{point:readback,..}=>point.distance(*readback)>1e-9,
                _=>true,
            },
            _=>true,
        })
    {
        return Err(unsupported(
            "native round-trip would change document information or persistent geometry",
        ));
    }
    Ok(())
}

fn bad(why: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "native_3dm",
        reason: why.into(),
    }
}
fn unsupported(why: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedInterchange(format!("native 3DM: {why}"))
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmLayer {
    /// ON_Color archive bytes: red, green, blue, transparency (0 = opaque).
    pub color: [u8; 4],
    pub plot_color: [u8; 4],
    pub plot_weight_mm: f64,
    /// Layer-local persistent state; a hidden/locked parent can further restrict children.
    pub visible: bool,
    pub locked: bool,
    pub expanded: bool,
    pub material_index: Option<i32>,
    pub index: i32,
    pub id: [u8; 16],
    pub parent_id: [u8; 16],
    pub name: String,
}
/// Original, untrimmed support of an accepted B-Rep face. Spatial control points
/// and plane origins are in metres; knot vectors, trim UVs and parameter ranges
/// remain in their original chart. Plane extents are distances in archive units.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Native3dmFaceSupport {
    Nurbs(NurbsSurface),
    SweptArc { profile: Curve3D, displacement: Vec3 },
    Cylinder { frame: tomo_geom::Plane, radius: f64 },
    Sphere { frame: tomo_geom::Plane, radius: f64 },
    Plane {
        plane_m: tomo_geom::Plane,
        u_domain: [f64; 2],
        v_domain: [f64; 2],
        u_extents: [f64; 2],
        v_extents: [f64; 2],
    },
}
/// Ordered exactly as ON_Brep.m_T, indexed by the original trim index. Includes its
/// native pcurve rather than deriving it again from projected model-space vertices.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmTrimSource {
    pub face_index: usize,
    pub loop_index: usize,
    /// usize::MAX for an OpenNURBS singular trim with no 3D edge.
    pub edge_index: usize,
    pub curve_2d_index: usize,
    pub reversed_edge: bool,
    pub curve: crate::brep::v2::PCurve2D,
}
/// Authored 3D edge curve and parameter interval, in ON_Brep.m_E order.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmEdgeSource {
    pub curve_index: usize,
    pub vertex_indices: [usize; 2],
    pub domain: crate::brep::v2::ParameterRange,
    pub curve: Curve3D,
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmBrepSource {
    /// ON_BrepFace.m_bRev in source order. Native trims stay in surface orientation;
    /// canonical coedges are oriented along the material boundary instead.
    pub face_reversed: Vec<bool>,
    pub edges: Vec<Native3dmEdgeSource>,
    pub supports: Vec<Native3dmFaceSupport>,
    pub face_surface_indices: Vec<usize>,
    pub trims: Vec<Native3dmTrimSource>,
}
/// UUIDs are the exact 16 archive bytes (first three UUID fields little-endian).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmObject {
    pub attributes: Native3dmAttributes,
    pub id: [u8; 16],
    pub layer_index: i32,
    pub geometry: Native3dmGeometry,
    /// Authored support surfaces and trim curves, before internal plane-chart normalization.
    /// Present for native ON_Brep only; topology is editable in `geometry`.
    pub source_brep: Option<Native3dmBrepSource>,
    #[serde(skip)]
    restored_entity: Option<String>,
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Native3dmGeometry {
    Instance(Native3dmInstance),
    /// Canonical body coordinates are in metres.
    Body(crate::brep::v2::BrepBodyV2),
    Point(Vec3),
    Curve(Curve3D),
    Surface(Surface3D),
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmGeometryFile {
    /// Known non-geometric tables omitted from the DTO (including plugin-private
    /// user data). The host may retain the original archive for a full document.
    /// Future/unrecognized table codes are not assumed optional.
    pub omitted_tables: Vec<Native3dmOmittedTable>,
    pub metadata: Native3dmMetadata,
    pub version: u32,
    pub unit_system: u32,
    pub layers: Vec<Native3dmLayer>,
    pub objects: Vec<Native3dmObject>,
}
/// Classification of a native *geometry* record for the editable v2 session.
/// This does not imply layer/material/group data is stored in a geometry checkpoint.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize)]
pub enum Native3dmSessionKind {
    Body,
    StandalonePoint,
    StandaloneCurve,
    StandaloneSurface,
    BlockMember,
    BlockOccurrence,
}

impl Native3dmObject {
    pub fn session_kind(&self) -> Native3dmSessionKind {
        if self.attributes.mode == 3 {
            Native3dmSessionKind::BlockMember
        } else {
            match &self.geometry {
                Native3dmGeometry::Point(_) => Native3dmSessionKind::StandalonePoint,
                Native3dmGeometry::Body(_) => Native3dmSessionKind::Body,
                Native3dmGeometry::Curve(_) => Native3dmSessionKind::StandaloneCurve,
                Native3dmGeometry::Surface(_) => Native3dmSessionKind::StandaloneSurface,
                Native3dmGeometry::Instance(_) => Native3dmSessionKind::BlockOccurrence,
            }
        }
    }

    fn session_geometry(&self) -> R<KernelEntityV2> {
        // Canonical geometry already uses OpenNURBS byte-order hex. Keep this
        // established entity ID; the graph links it to an ordinary UUID string.
        let id = self
            .id
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let alias=self.restored_entity.clone().unwrap_or_else(||id.clone());
        match &self.geometry {
            Native3dmGeometry::Point(point) => Ok(KernelEntityV2::Point {
                id: EntityIdV2(alias),
                point: *point,
            }),
            Native3dmGeometry::Body(body) if body.id.0 == id || self.restored_entity.as_ref()==Some(&body.id.0) => {
                Ok(KernelEntityV2::Body { body: body.clone() })
            }
            Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) => {
                Ok(KernelEntityV2::Body {
                    body: native_natural_sheet(crate::brep::v2::BodyId(id), surface)?,
                })
            }
            Native3dmGeometry::Curve(
                curve @ (Curve3D::Line { .. }
                | Curve3D::Arc { .. }
                | Curve3D::Circle { .. }
                | Curve3D::NurbsCurve { .. }),
            ) => Ok(KernelEntityV2::Curve {
                id: EntityIdV2(alias),
                curve: curve.clone(),
            }),
            _ => Err(unsupported(
                "unknown geometry eligibility or inconsistent native UUID",
            )),
        }
    }
}

impl Native3dmGeometryFile {
    /// Preflight the whole geometry table, not just the bodies from it. Do not
    /// insert definition geometry as model geometry or flatten block occurrences.
    /// The original DTO remains the owner of native charts, metadata and assignments.
    pub fn prepare_session_geometry(&self) -> R<Vec<KernelEntityV2>> {
        if !(1..=4096).contains(&self.objects.len()) {
            return Err(unsupported(
                "session geometry batch requires 1 to 4096 objects",
            ));
        }
        // Two passes: a late unsupported item cannot trigger cloning the preceding
        // bodies or inserting even a single mutable record in the session.
        for o in &self.objects {
            match o.session_kind() {
                Native3dmSessionKind::Body
                | Native3dmSessionKind::StandalonePoint
                | Native3dmSessionKind::StandaloneCurve
                | Native3dmSessionKind::StandaloneSurface => (),
                kind => {
                    return Err(unsupported(&format!(
                    "object {:02x?} is {kind:?}, cannot be imported without a block-aware session",
                    o.id
                )))
                }
            }
        }
        self.objects
            .iter()
            .map(Native3dmObject::session_geometry)
            .collect()
    }
}

/// A standalone ON_NurbsSurface has no trimming loops. Only in that case
/// may its natural rectangle become a new open sheet. Never apply this
/// path to an ON_Brep face: its loops, holes and face sense are authoritative.
fn native_natural_sheet(
    id: crate::brep::v2::BodyId,
    s: &NurbsSurface,
) -> R<crate::brep::v2::BrepBodyV2> {
    use crate::brep::v2::{sweep_extrude, validate, ParameterRange, SurfaceDomain};
    // DTO fields are public, so preflight shapes even if the caller didn't
    // get its value from our byte reader. Guard all indices before use.
    if s.num_u < 2
        || s.num_v < 2
        || s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.control_points.len() > MAX_CVS
        || !(1..=63).contains(&s.degree_u)
        || !(1..=63).contains(&s.degree_v)
        || s.degree_u >= s.num_u
        || s.degree_v >= s.num_v
    {
        return Err(bad("invalid open sheet control net"));
    }
    crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u)?;
    crate::basis::validate_knots(s.num_v, s.degree_v, &s.knots_v)?;
    let u = s.domain_u();
    let v = s.domain_v();
    if ![
        (&s.knots_u, s.degree_u, s.num_u, u),
        (&s.knots_v, s.degree_v, s.num_v, v),
    ]
    .iter()
    .all(|(knots, degree, n, (a, b))| {
        knots[..=*degree].iter().all(|k| k == a) && knots[*n..].iter().all(|k| k == b)
    }) {
        return Err(unsupported(
            "standalone surface has no clamped natural boundary",
        ));
    }
    let final_u = s.num_u - 1;
    let final_v = s.num_v - 1;
    let cp = |u: usize, v: usize| s.control_points[u * s.num_v + v];
    let corners = [
        cp(0, 0).pos,
        cp(final_u, 0).pos,
        cp(final_u, final_v).pos,
        cp(0, final_v).pos,
    ];
    let support =
        |d: usize, k: &[f64], controls: Vec<ControlPoint>| -> R<(Curve3D, ParameterRange)> {
            let curve = NurbsCurve::new(d, k.to_vec(), controls, false)?;
            let (min, max) = curve.domain();
            Ok((Curve3D::NurbsCurve { curve }, ParameterRange { min, max }))
        };
    let eu = |v| {
        support(
            s.degree_u,
            &s.knots_u,
            (0..s.num_u).map(|u| cp(u, v)).collect(),
        )
    };
    let ev = |u| {
        support(
            s.degree_v,
            &s.knots_v,
            (0..s.num_v).map(|v| cp(u, v)).collect(),
        )
    };
    let domain = SurfaceDomain {
        u: ParameterRange { min: u.0, max: u.1 },
        v: ParameterRange { min: v.0, max: v.1 },
    };
    let b = sweep_extrude::patch(
        id,
        Surface3D::NurbsSurface { surface: s.clone() },
        domain,
        corners,
        [eu(0)?, ev(final_u)?, eu(final_v)?, ev(0)?],
        1e-9,
    )?;
    validate::validate(&b, 1e-9)?;
    Ok(b)
}

/// Read a native file, then commit all eligible exact geometry as one revision.
/// The source bytes are borrowed and unchanged; retain them for full archive re-export.
/// Returns the parsed native document alongside the edit receipt: native layer/group/
/// material assignments and chart metadata remain on that DTO, *not* in the geometry
/// session checkpoint. An unsupported object, invalid record, or stale session leaves
/// the entire session unchanged. For inspection-only imports, use `read_native_3dm`.
pub fn import_native_3dm_geometry_at(
    bytes: &[u8],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<(Native3dmGeometryFile, KernelReplyV2), KernelSessionErrorV2> {
    let file = read_native_3dm(bytes)?;
    let entities = file.prepare_session_geometry()?;
    let reply = session.import_entities_atomic_at(expected_revision, entities)?;
    Ok((file, reply))
}

#[path = "io_3dm_v2/document_mapping.rs"]
mod document_mapping;
#[cfg(test)]
use document_mapping::document_id;
use document_mapping::map_native_document;
pub use document_mapping::{
    import_native_3dm_document_at, import_native_3dm_reference_at, prepare_native_3dm_document,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Native3dmOmittedTable {
    pub type_code: u32,
    pub byte_length: u64,
}

const UUID_LAYER: [u8; 16] = [
    0x13, 0x98, 0x80, 0x95, 0x85, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
const UUID_CURVE: [u8; 16] = [
    0xdd, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
const UUID_SURFACE: [u8; 16] = [
    0xde, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];
const CLASS: u32 = 0x27ffa;
const CLASS_DATA: u32 = 0x2fffc;
const TABLE_END: u32 = u32::MAX;
const MAX_CVS: usize = 1_000_000;
struct Read<'a>(&'a [u8]);
impl<'a> Read<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let (a, b) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| bad("truncated data"))?;
        self.0 = b;
        Ok(a)
    }
    fn bytes<const N: usize>(&mut self) -> R<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| bad("truncated field"))
    }
    fn byte(&mut self) -> R<u8> {
        Ok(self.bytes::<1>()?[0])
    }
    fn u32(&mut self) -> R<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn i32(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.bytes()?))
    }
    fn f64(&mut self) -> R<f64> {
        let n = f64::from_le_bytes(self.bytes()?);
        if !n.is_finite() {
            return Err(bad("non-finite geometry"));
        }
        Ok(n)
    }
    fn done(&self) -> R<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(bad("unexpected trailing data"))
        }
    }
    fn chunk(&mut self) -> R<Chunk<'a>> {
        let tag = self.u32()?;
        let value = u64::from_le_bytes(self.bytes()?);
        if tag & 0x8000_0000 != 0 {
            return Ok(Chunk {
                tag,
                value,
                data: &[],
                crc: None,
            });
        }
        let bytes = self
            .take(usize::try_from(value).map_err(|_| bad("chunk length exceeds address space"))?)?;
        if tag & 0x8000 != 0 {
            let (data, crc) = bytes
                .split_at_checked(bytes.len().checked_sub(4).ok_or_else(|| bad("short CRC"))?)
                .ok_or_else(|| bad("short chunk"))?;
            Ok(Chunk {
                tag,
                value,
                data,
                crc: Some(u32::from_le_bytes(crc.try_into().map_err(|_| bad("CRC"))?)),
            })
        } else {
            Ok(Chunk {
                tag,
                value,
                data: bytes,
                crc: None,
            })
        }
    }
    fn expect(&mut self, tag: u32) -> R<Chunk<'a>> {
        let c = self.chunk()?;
        if c.tag != tag {
            return Err(bad("unexpected chunk type/order"));
        }
        Ok(c)
    }
    fn end(&mut self, tag: u32) -> R<()> {
        if self.expect(tag)?.value != 0 {
            return Err(bad("invalid end marker"));
        }
        self.done()
    }
}
struct Chunk<'a> {
    tag: u32,
    value: u64,
    data: &'a [u8],
    crc: Option<u32>,
}
fn crc32(chunks: &[&[u8]]) -> u32 {
    let mut c = u32::MAX;
    for p in chunks {
        for &b in *p {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = (c >> 1) ^ ((0u32.wrapping_sub(c & 1)) & 0xedb88320);
            }
        }
    }
    !c
}
impl Chunk<'_> {
    fn check(&self, bytes: &[&[u8]]) -> R<()> {
        if self.crc != Some(crc32(bytes)) {
            return Err(bad("chunk CRC mismatch"));
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum ClassSite {
    LayerRecord,
    ObjectGeometry,
    OtherClass,
}
fn class<'a>(parent: Chunk<'a>) -> R<([u8; 16], Chunk<'a>)> {
    class_in(parent, ClassSite::OtherClass)
}
fn class_in<'a>(parent: Chunk<'a>, site: ClassSite) -> R<([u8; 16], Chunk<'a>)> {
    let mut r = Read(parent.data);
    let id = r.expect(0x2fffb)?;
    id.check(&[id.data])?;
    let id = id.data.try_into().map_err(|_| bad("invalid class UUID"))?;
    let data = r.expect(CLASS_DATA)?;
    // User-data is not geometry; refuse rather than silently dropping unknown extensions.
    if r.0.starts_with(&0x27ffdu32.to_le_bytes()) {
        return Err(unsupported(match site {
            ClassSite::LayerRecord => "class user data (layer record)",
            ClassSite::ObjectGeometry => "class user data (object geometry)",
            ClassSite::OtherClass => "class user data (other native class)",
        }));
    }
    r.end(0x80027fff)?;
    Ok((id, data))
}
fn layer(c: Chunk<'_>) -> R<Native3dmLayer> {
    c.check(&[])?;
    let mut rec = Read(c.data);
    let (id, d) = class_in(rec.expect(CLASS)?, ClassSite::LayerRecord)?;
    rec.done()?;
    decode_layer_class(id, d)
}

fn decode_layer_class(id: [u8; 16], d: Chunk<'_>) -> R<Native3dmLayer> {
    if id != UUID_LAYER {
        return Err(unsupported("unknown layer class"));
    }
    let mut p = Read(d.data);
    let vers = p.byte()?;
    if !(0x17..=0x1f).contains(&vers) {
        return Err(unsupported("layer record version"));
    }
    let legacy_mode = p.i32()?;
    let index = p.i32()?;
    if index < 0 {
        return Err(bad("negative layer index"));
    }
    p.take(4)?; // IGES level
    let material_index = match p.i32()? {
        -1 => None,
        i if i >= 0 => Some(i),
        _ => return Err(bad("invalid layer material index")),
    };
    p.take(4)?; // Obsolete model index.
    let color = p.bytes()?;
    p.take(20)?; // Obsolete line style.
    let n = p.u32()? as usize;
    if n == 0 || n > 65536 {
        return Err(bad("invalid layer name length"));
    }
    let raw = p.take(2 * n)?;
    let units: Vec<_> = raw
        .chunks_exact(2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .collect();
    if units.last() != Some(&0) || units[..n - 1].contains(&0) {
        return Err(bad("invalid layer name terminator"));
    }
    let name = String::from_utf16(&units[..n - 1]).map_err(|_| bad("invalid layer name"))?;
    let flag = |r: &mut Read<'_>| -> R<bool> {
        match r.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("invalid layer status flag")),
        }
    };
    let visible = flag(&mut p)? && legacy_mode != 1;
    p.i32()?; // Line pattern table reference; outside this geometry DTO.
    let plot_color = p.bytes()?;
    let plot_weight_mm = p.f64()?;
    let locked = flag(&mut p)? || legacy_mode == 2;
    let id = p.bytes()?;
    let parent_id = p.bytes()?;
    let expanded = flag(&mut p)?;
    let prefix = d.data.len() - p.0.len();
    let nested = p.expect(0x40008000)?;
    // Only the simple rendering attributes block is currently supported.
    if nested.data.len() != 12 {
        return Err(unsupported("layer rendering attributes"));
    }
    nested.check(&[nested.data])?;
    let suffix = p.0;
    if (vers >= 0x18 && suffix.len() < 16) || (vers >= 0x1a && suffix.last() != Some(&0)) {
        return Err(bad("truncated layer attributes"));
    }
    d.check(&[&d.data[..prefix], suffix])?;
    Ok(Native3dmLayer {
        color,
        plot_color,
        plot_weight_mm,
        visible,
        locked,
        expanded,
        material_index,
        index,
        id,
        parent_id,
        name,
    })
}
fn dim(p: &mut Read<'_>) -> R<bool> {
    if p.i32()? != 3 {
        return Err(unsupported("non-3D standalone geometry"));
    }
    match p.i32()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(bad("invalid rational flag")),
    }
}
fn axis(order: u32, n: u32) -> R<(usize, usize)> {
    if !(2..=64).contains(&order) || n < order || n as usize > MAX_CVS {
        return Err(unsupported("unsupported spline order or control count"));
    }
    Ok((order as usize - 1, n as usize))
}
fn knots(p: &mut Read<'_>, degree: usize, n: usize) -> R<Vec<f64>> {
    let count = p.u32()? as usize;
    if count != n + degree - 1 || count > p.0.len() / 8 {
        return Err(bad("knot count mismatch"));
    }
    let mut k = Vec::with_capacity(count + 2);
    k.push(0.);
    for _ in 0..count {
        k.push(p.f64()?);
    }
    let a = k[1];
    let b = k[count];
    if k[1..=degree].iter().any(|&x| x != a) || k[count + 1 - degree..].iter().any(|&x| x != b) {
        return Err(unsupported("unclamped or periodic knot vector"));
    }
    if a >= b || k[1..].windows(2).any(|w| w[0] > w[1]) {
        return Err(bad("invalid spline domain"));
    }
    if k[1..].windows(degree + 1).any(|w| w[0] == w[degree]) {
        return Err(unsupported("discontinuous interior spline span"));
    }
    k[0] = a;
    k.push(b);
    Ok(k)
}
fn controls(p: &mut Read<'_>, n: usize, rat: bool) -> R<Vec<ControlPoint>> {
    if p.u32()? as usize != n || n > MAX_CVS || n > p.0.len() / (if rat { 32 } else { 24 }) {
        return Err(bad("control net length mismatch"));
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let x = p.f64()?;
        let y = p.f64()?;
        let z = p.f64()?;
        let w = if rat { p.f64()? } else { 1. };
        if w <= 0. {
            return Err(unsupported("nonpositive NURBS weights"));
        }
        out.push(ControlPoint::new(Vec3::new(x / w, y / w, z / w), w));
    }
    Ok(out)
}
fn geom(id: [u8; 16], d: Chunk<'_>, kind: u64) -> R<Native3dmGeometry> {
    if !matches!((id, kind), (UUID_CURVE, 4) | (UUID_SURFACE, 8)) {
        return Err(unsupported(
            "unsupported native geometry class or object type",
        ));
    }
    d.check(&[d.data])?;
    let mut p = Read(d.data);
    let ver = p.byte()?;
    match id {
        UUID_CURVE => {
            if !matches!(ver, 0x10 | 0x11) {
                return Err(unsupported("NURBS curve version"));
            }
            let rat = dim(&mut p)?;
            let (deg, n) = axis(p.u32()?, p.u32()?)?;
            p.take(56)?;
            let k = knots(&mut p, deg, n)?;
            let cp = controls(&mut p, n, rat)?;
            if ver == 0x11 && p.byte()? > 1 {
                return Err(bad("invalid friendly tag"));
            }
            p.done()?;
            let closed = cp[0].pos == cp[n - 1].pos;
            Ok(Native3dmGeometry::Curve(Curve3D::NurbsCurve {
                curve: NurbsCurve::new(deg, k, cp, closed)?,
            }))
        }
        _ => {
            if ver != 0x10 {
                return Err(unsupported("NURBS surface version"));
            }
            let rat = dim(&mut p)?;
            let ou = p.u32()?;
            let ov = p.u32()?;
            let (du, nu) = axis(ou, p.u32()?)?;
            let (dv, nv) = axis(ov, p.u32()?)?;
            let count = nu
                .checked_mul(nv)
                .filter(|n| *n <= MAX_CVS)
                .ok_or_else(|| bad("surface net limit"))?;
            p.take(56)?;
            let ku = knots(&mut p, du, nu)?;
            let kv = knots(&mut p, dv, nv)?;
            let cp = controls(&mut p, count, rat)?;
            p.done()?;
            Ok(Native3dmGeometry::Surface(Surface3D::NurbsSurface {
                surface: NurbsSurface::new(du, dv, ku, kv, nu, nv, cp)?,
            }))
        }
    }
}
fn object(c: Chunk<'_>, unit: Option<u32>, version:u32, identity_budget:&mut u64) -> R<Native3dmObject> {
    c.check(&[])?;
    let mut p = Read(c.data);
    let kind = p.expect(0x82000071)?.value;
    let class_start=p.0;
    let class=p.expect(CLASS)?;
    let class_bytes=&class_start[..class_start.len()-p.0.len()];
    let (cl, data) = class_in(class, ClassSite::ObjectGeometry)?;

    let attr = p.expect(0x02008072)?;
    attr.check(&[attr.data])?;
    let mut a = Read(attr.data);
    if a.byte()? >> 4 != 2 {
        return Err(unsupported("object attributes version"));
    }
    let id = a.bytes()?;
    let layer_index = a.i32()?;
    let attributes = document_metadata::attributes(&mut a)?;
    a.done()?;
    let hint=if p.0.starts_with(&standard_user_strings::ATTR_DATA.to_le_bytes()) {
        // Definition member geometry uses the same digest/UUID binding as
        // other objects. Its owner and membership are independently validated
        // from the native definition table before atomic graph admission.
        if !matches!(kind,1|4|16) {
            return Err(unsupported("identity extension is unsupported for this native object kind"));
        }
        let envelope=p.expect(standard_user_strings::ATTR_DATA)?;
        *identity_budget=identity_budget.checked_sub(envelope.value).ok_or_else(||unsupported("total native authored identity budget"))?;
        Some(standard_user_strings::identity_value(envelope,version)?)
    }else{None};
    p.end(0x8200007f)?;
    if id == [0; 16] {
        return Err(bad("object missing persistent UUID"));
    }
    let units = unit.ok_or_else(|| bad("missing archive units before geometry"))?;
    let (mut geometry, source_brep) = if cl == document_metadata::INSTANCE && kind == 4096 {
        (
            Native3dmGeometry::Instance(document_metadata::instance(
                data,
                brep_import::unit_scale(units)?,
            )?),
            None,
        )
    } else if cl == brep_import::CLASS_BREP && kind == 16 {
        let authored_engineering=match hint.as_ref() {
            Some((key,value)) if key==authored_identity::KEY=>{authored_identity::Identity::bound(value,id,units,class_bytes)?; true},
            _=>false,
        };
        let (body, source) = brep_import::body_engineering(data, id, units, authored_engineering)?;
        (Native3dmGeometry::Body(body), Some(source))
    } else if let Some(curve) = write_geometry::decode_analytic_curve(cl, &data, kind, units)? {
        (curve, None)
    } else {
        let mut g = geom(cl, data, kind)?;
        let scale = brep_import::unit_scale(units)?;
        let cps = match &mut g {
            Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) => &mut curve.control_points,
            Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) => {
                &mut surface.control_points
            }
            _ => return Err(unsupported("unknown geometry unit conversion")),
        };
        for cp in cps {
            let p = cp.pos * scale;
            if ![p.x, p.y, p.z].into_iter().all(f64::is_finite) {
                return Err(bad("unit conversion overflow"));
            }
            cp.pos = p;
        }
        (g, None)
    };
    let restored_entity=match (hint,&mut geometry) {
        (Some((key,value)),Native3dmGeometry::Body(body)) if key==authored_identity::KEY=>Some(authored_identity::Identity::restore(&value,id,units,class_bytes,body)?),
        (Some((key,value)),Native3dmGeometry::Curve(_)|Native3dmGeometry::Point(_)) if key==authored_identity::ENTITY_KEY=>Some(authored_identity::EntityIdentity::restore(&value,id,units,class_bytes)?),
        (Some(_),_)=>return Err(unsupported("authored identity kind does not match native geometry")),
        _=>None,
    };
    Ok(Native3dmObject {
        restored_entity,
        attributes,
        id,
        layer_index,
        geometry,
        source_brep,
    })
}
fn writer_version_only(c: &Chunk<'_>) -> R<bool> {
    let mut records = Read(c.data);
    let first = records.chunk()?;
    if first.tag != write_container::OPENNURBS_VERSION
        || first.value == 0
        || first.value > u32::MAX.into()
    {
        return Ok(false);
    }
    let second = records.chunk()?;
    if second.tag != TABLE_END {
        return Ok(false);
    }
    if second.value != 0 {
        return Err(bad("invalid producer-only Properties terminator"));
    }
    records.done()?;
    Ok(true)
}

/// Strict geometry import. Returns no partial scene on an unsupported object.
pub fn read_native_3dm(bytes: &[u8]) -> R<Native3dmGeometryFile> {
    if bytes.len() > MAX_NATIVE_3DM_DOCUMENT_BYTES {
        return Err(unsupported("native document exceeds strict archive byte budget"));
    }
    let mut p = Read(bytes);
    let header = p.take(32)?;
    if !header.starts_with(b"3D Geometry File Format ") {
        return Err(bad("not a native Rhino archive"));
    }
    let v = std::str::from_utf8(&header[24..])
        .map_err(|_| bad("invalid header version"))?
        .trim_start_matches(' ');
    let version = match v {
        "50" => 50,
        "60" => 60,
        "70" => 70,
        "80" => 80,
        _ => {
            return Err(unsupported(
                "archive version; requires native version 50/60/70/80",
            ))
        }
    };
    p.expect(1)?;
    let mut unit = None;
    let mut metadata = Native3dmMetadata::default();
    let mut identity_budget = MAX_NATIVE_3DM_IDENTITY_BYTES;
    let mut metadata_tables = BTreeSet::new();
    let mut omitted_tables = Vec::new();
    let (mut sl, mut so, mut ss) = (false, false, false);
    let (mut layers, mut objects) = (Vec::new(), Vec::new());
    let mut ids = BTreeSet::new();
    let mut indices = BTreeSet::new();
    loop {
        let c = p.chunk()?;
        match c.tag {
            0x7fff => {
                let mut end = Read(c.data);
                if u64::from_le_bytes(end.bytes()?) != bytes.len() as u64 {
                    return Err(bad("EOF size mismatch"));
                }
                end.done()?;
                p.done()?;
                break;
            }
            0x10000011 | 0x10000013 | 0x10000015 => {
                let seen = match c.tag {
                    0x10000011 => &mut sl,
                    0x10000013 => &mut so,
                    _ => &mut ss,
                };
                if *seen {
                    return Err(bad("duplicate table"));
                }
                *seen = true;
                let mut t = Read(c.data);
                loop {
                    let n = t.chunk()?;
                    if n.tag == TABLE_END {
                        if n.value != 0 {
                            return Err(bad("bad table terminator"));
                        }
                        t.done()?;
                        break;
                    }
                    match (c.tag, n.tag) {
                        (0x10000011, 0x20008050) => {
                            let l = layer(n)?;
                            if l.id == [0; 16] || !ids.insert(l.id) || !indices.insert(l.index) {
                                return Err(bad("duplicate or missing layer identity"));
                            }
                            layers.push(l);
                        }
                        (0x10000013, 0x20008070) => {
                            if objects.len() == MAX_DOCUMENT_OBJECT_RECORDS {
                                return Err(unsupported("native object table outside strict reader budget"));
                            }
                            let o = object(n, unit, version, &mut identity_budget)?;
                            if !ids.insert(o.id) {
                                return Err(bad("duplicate object identity"));
                            }
                            objects.push(o);
                        }
                        (0x10000015, 0x20008031) => {
                            let u = metadata_inventory::decode_unit_settings(n)?.unit_system;
                            if unit.replace(u).is_some() {
                                return Err(bad("duplicate unit system"));
                            }
                        }
                        (0x10000015, _) => {}
                        _ => return Err(unsupported("unrecognized geometry table entry")),
                    }
                }
            }
            0x10000010 | 0x10000018 | 0x10000021 => {
                if !metadata_tables.insert(c.tag) {
                    return Err(bad("duplicate metadata table"));
                }
                document_metadata::read_table(c, &mut metadata)?;
            }
            // OpenNURBS ancillary tables: lights, document properties, bitmaps,
            // private plugin metadata, fonts, annotation styles, hatches, line
            // types, obsolete layer sets, texture maps and record history. They
            // are not canonical geometry. Preserve an omission inventory rather
            // than returning an apparently lossless document.
            0x10000014 if writer_version_only(&c)? => {
                // A producer compatibility marker is framing, not model data.
                if !metadata_tables.insert(c.tag) {
                    return Err(bad("duplicate native producer Properties table"));
                }
            }
            0x10000012 | 0x10000014 | 0x10000016 | 0x10000017 | 0x10000019 | 0x10000020
            | 0x10000022 | 0x10000023 | 0x10000024 | 0x10000025 | 0x10000026 => {
                if c.tag == 0x10000014 && !metadata_tables.insert(c.tag) {
                    return Err(bad("duplicate native producer Properties table"));
                }
                // Even opaque ancillary payloads need a well-framed table. An
                // application user table wraps its UUID and its opaque record.
                let mut ancillary = Read(c.data);
                if c.tag == 0x10000017 {
                    ancillary.expect(0x20008080)?;
                    ancillary.expect(0x20000081)?;
                    ancillary.end(TABLE_END)?;
                } else {
                    loop {
                        let entry = ancillary.chunk()?;
                        if entry.tag == TABLE_END {
                            if entry.value != 0 {
                                return Err(bad("invalid ancillary table end"));
                            }
                            ancillary.done()?;
                            break;
                        }
                    }
                }
                // The normal V7/V8 empty bitmap/mapping/style/light/hatch
                // tables have no omitted content. The parser above checked
                // their actual TABLE_END and complete payload, not just length.
                // Non-empty ancillary content remains explicit omission data.
                if !(write_container::EMPTY_COMPAT_TABLES.contains(&c.tag) && c.value == 12) {
                    omitted_tables.push(Native3dmOmittedTable {
                        type_code: c.tag,
                        byte_length: c.value,
                    });
                }
            }
            t if t & 0xffff0000 == 0x10000000 => {
                return Err(unsupported(&format!(
                    "unrecognized archive table 0x{t:08x}"
                )))
            }
            _ => return Err(unsupported("unexpected top-level archive chunk")),
        }
    }
    if !sl || !so || !ss {
        return Err(bad("required archive table is missing"));
    }
    if objects.iter().any(|o| !indices.contains(&o.layer_index)) {
        return Err(bad("object references unknown layer"));
    }
    validate_layer_hierarchy(&layers)?;
    document_metadata::validate(&metadata, &layers, &objects, &mut ids)?;
    Ok(Native3dmGeometryFile {
        omitted_tables,
        metadata,
        version,
        unit_system: unit.ok_or_else(|| bad("missing archive units"))?,
        layers,
        objects,
    })
}

// Proposed follow-on after first native parser's source freeze. Non-recursive:
// normal files may store a child before its parent, regardless of table order.
fn validate_layer_hierarchy(layers: &[Native3dmLayer]) -> R<()> {
    let by_id: std::collections::BTreeMap<_, _> = layers
        .iter()
        .enumerate()
        .map(|(idx, l)| (l.id, idx))
        .collect();
    let mut state = vec![0u8; layers.len()];
    for first in 0..layers.len() {
        if state[first] == 2 {
            continue;
        }
        let mut current = first;
        let mut trail = vec![];
        loop {
            match state[current] {
                2 => break,
                1 => return Err(bad("cyclic layer hierarchy")),
                _ => {}
            }
            state[current] = 1;
            trail.push(current);
            let parent = layers[current].parent_id;
            if parent == [0; 16] {
                break;
            }
            current = *by_id
                .get(&parent)
                .ok_or_else(|| bad("missing parent layer UUID"))?;
        }
        for idx in trail {
            state[idx] = 2;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "io_3dm_v2/tests.rs"]
mod tests;

/// Native OpenNURBS topology, not a polygon soup. Each adjacency is checked
/// in both directions, and each trim's parametric lift must coincide with its
/// source 3D edge in the same orientation over the whole (linear) interval.
#[path = "io_3dm_v2/brep_import.rs"]
mod brep_import;
#[cfg(test)]
#[path = "io_3dm_v2/brep_tests.rs"]
mod brep_tests;

/// Native model tables and assignments. Geometry and instance occurrences are
/// deliberately separate: inserting a block never duplicates its definition.
#[path = "io_3dm_v2/document_metadata.rs"]
mod document_metadata;
pub use document_metadata::{
    Native3dmAttributes, Native3dmBlock, Native3dmGroup, Native3dmInstance, Native3dmMaterial,
    Native3dmMaterialSource, Native3dmMetadata,
};

#[cfg(test)]
#[path = "io_3dm_v2/metadata_tests.rs"]
mod metadata_tests;

#[cfg(test)]
#[path = "io_3dm_v2/metadata_graph_tests.rs"]
mod metadata_graph_tests;

#[cfg(test)]
#[path = "brep/v2/io_3dm_document_tests.rs"]
mod stage2_native_tests;

#[cfg(test)]
#[path = "io_3dm_v2/write_roundtrip_tests.rs"]
mod write_roundtrip_tests;

#[cfg(test)]
#[path = "io_3dm_v2/n17_cold_oracle_witness.rs"]
mod n17_cold_oracle_witness;

#[cfg(test)]
#[path = "io_3dm_v2/n19_mixed_oracle_witness.rs"]
mod n19_mixed_oracle_witness;
