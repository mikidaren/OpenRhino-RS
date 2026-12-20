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

#[path = "io_3dm_v2/write_container.rs"]
mod write_container;
#[path = "io_3dm_v2/write_document.rs"]
mod write_document;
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
    let plan = write_document::prepare(session)?.with_source_curves(source);
    let units = plan.unit_system();
    let metres_per_unit = brep_import::unit_scale(units)?;
    let version = match version {
        Native3dmWriteVersion::V7 => ArchiveVersion::V7,
        Native3dmWriteVersion::V8 => ArchiveVersion::V8,
    };
    // The writer checks its own output by decoding it back into a second
    // canonical document. Keep that verification bounded separately from
    // the low-level archive framing ceiling.
    const MAX_VERIFIED_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
    let mut writer = ArchiveWriter::new(
        version,
        "TOMO3D",
        MAX_VERIFIED_ARCHIVE_BYTES.min(MAX_ARCHIVE_BYTES),
    )?;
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
    if graph != *expected
        || entities.len() != session.entities().count()
        || entities.iter().any(|e| session.entity(&e.id()) != Some(e))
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
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Native3dmGeometry {
    Instance(Native3dmInstance),
    /// Canonical body coordinates are in metres.
    Body(crate::brep::v2::BrepBodyV2),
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
        match &self.geometry {
            Native3dmGeometry::Body(body) if body.id.0 == id => {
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
                id: EntityIdV2(id),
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

fn document_id(mut raw: [u8; 16]) -> DocumentIdV2 {
    // OpenNURBS is little-endian for GUID Data1/Data2/Data3 only.
    raw[..4].reverse();
    raw[4..6].reverse();
    raw[6..8].reverse();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut id = String::with_capacity(36);
    for (i, byte) in raw.into_iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            id.push('-');
        }
        id.push(char::from(HEX[(byte >> 4) as usize]));
        id.push(char::from(HEX[(byte & 0x0f) as usize]));
    }
    DocumentIdV2(id)
}

fn optional_document_id(raw: [u8; 16]) -> Option<DocumentIdV2> {
    (raw != [0; 16]).then(|| document_id(raw))
}

fn material_document_row(m: &Native3dmMaterial) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        id: document_id(m.id),
        name: m.name.clone(),
        plugin_id: optional_document_id(m.plugin_id),
        ambient: m.ambient,
        diffuse: m.diffuse,
        emission: m.emission,
        specular: m.specular,
        reflection: m.reflection,
        transparent: m.transparent,
        ior: m.ior,
        reflectivity: m.reflectivity,
        shine: m.shine,
        transparency: m.transparency,
        shareable: m.shareable,
        disable_lighting: m.disable_lighting,
        fresnel: m.fresnel,
        reflection_glossiness: m.reflection_glossiness,
        refraction_glossiness: m.refraction_glossiness,
        fresnel_ior: m.fresnel_ior,
        render_material_id: optional_document_id(m.render_material_id),
        use_texture_alpha: m.use_texture_alpha,
    }
}

fn map_native_document(
    native: &Native3dmGeometryFile,
) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    if !(1..=4096).contains(&native.objects.len()) {
        return Err(unsupported(
            "native document requires 1 to 4096 geometry/occurrence records",
        ));
    }
    let metres_per_unit = brep_import::unit_scale(native.unit_system)?;
    let layer_ids: BTreeMap<_, _> = native
        .layers
        .iter()
        .map(|l| (l.index, document_id(l.id)))
        .collect();
    let materials: Vec<_> = native
        .metadata
        .materials
        .iter()
        .map(material_document_row)
        .collect();
    let material_rows: BTreeMap<_, _> = native
        .metadata
        .materials
        .iter()
        .zip(&materials)
        .map(|(native, document)| (native.index, &document.id))
        .collect();
    let material_id = |index: Option<i32>| {
        index
            .map(|i| {
                material_rows
                    .get(&i)
                    .map(|id| (*id).clone())
                    .ok_or_else(|| bad("missing assigned material"))
            })
            .transpose()
    };
    let layers = native
        .layers
        .iter()
        .map(|l| {
            Ok(DocumentLayerV2 {
                id: document_id(l.id),
                name: l.name.clone(),
                parent: optional_document_id(l.parent_id),
                material: material_id(l.material_index)?,
                color: l.color,
                plot_color: l.plot_color,
                plot_weight_mm: l.plot_weight_mm,
                visible: l.visible,
                locked: l.locked,
                expanded: l.expanded,
            })
        })
        .collect::<R<_>>()?;

    let mut groups: Vec<_> = native
        .metadata
        .groups
        .iter()
        .map(|g| DocumentGroupV2 {
            id: document_id(g.id),
            name: g.name.clone(),
            members: Vec::new(),
        })
        .collect();
    let group_rows: BTreeMap<_, _> = native
        .metadata
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.index, i))
        .collect();

    let mut member_owners = BTreeMap::new();
    let definitions = native
        .metadata
        .blocks
        .iter()
        .map(|b| {
            let id = document_id(b.id);
            let members = b
                .members
                .iter()
                .map(|&raw| {
                    if member_owners.insert(raw, id.clone()).is_some() {
                        return Err(bad("definition member has two owners"));
                    }
                    Ok(document_id(raw))
                })
                .collect::<R<_>>()?;
            Ok(DocumentDefinitionV2 {
                id,
                name: b.name.clone(),
                description: b.description.clone(),
                url: b.url.clone(),
                url_tag: b.url_tag.clone(),
                units: b.units,
                metres_per_unit: b.metres_per_unit,
                custom_unit_name: b.custom_unit_name.clone(),
                members,
            })
        })
        .collect::<R<_>>()?;

    let mut objects = Vec::new();
    let mut instances = Vec::new();
    let mut model_entities = Vec::new();
    for o in &native.objects {
        let id = document_id(o.id);
        let layer = layer_ids
            .get(&o.layer_index)
            .ok_or_else(|| bad("missing object layer"))?
            .clone();
        let material = material_id(o.attributes.material_index)?;
        let material_source = match o.attributes.material_source {
            Native3dmMaterialSource::Layer => DocumentMaterialSourceV2::Layer,
            Native3dmMaterialSource::Object => DocumentMaterialSourceV2::Object,
            Native3dmMaterialSource::Parent => DocumentMaterialSourceV2::Parent,
        };
        let (mode, owner) = match (o.attributes.mode, member_owners.get(&o.id)) {
            (0, None) => (DocumentObjectModeV2::Normal, DocumentOwnerV2::Model),
            (1, None) => (DocumentObjectModeV2::Hidden, DocumentOwnerV2::Model),
            (2, None) => (DocumentObjectModeV2::Locked, DocumentOwnerV2::Model),
            (3, Some(definition)) => (
                DocumentObjectModeV2::DefinitionMember,
                DocumentOwnerV2::Definition {
                    id: definition.clone(),
                },
            ),
            _ => return Err(bad("invalid document object ownership")),
        };
        // The canonical document records membership per group, not an
        // object's ordered Rhino group stack (whose last item is TopGroup).
        // Round-trip only the stacks representable in group-table order;
        // the raw native reader still exposes the original vector.
        let mut previous_group = None;
        for g in &o.attributes.group_indices {
            let &i = group_rows
                .get(g)
                .ok_or_else(|| bad("missing assigned group"))?;
            if previous_group.is_some_and(|prior| prior >= i) {
                return Err(unsupported(
                    "object group stack order cannot be preserved by the canonical document",
                ));
            }
            groups[i].members.push(id.clone());
            previous_group = Some(i);
        }
        let name = o.attributes.name.clone();
        if let Native3dmGeometry::Instance(i) = &o.geometry {
            instances.push(DocumentInstanceV2 {
                id,
                owner,
                definition: document_id(i.definition_id),
                layer,
                material,
                material_source,
                mode,
                name,
                native_transform: i.archive_transform,
                metre_transform: i.transform,
            });
        } else {
            let entity = o.session_geometry()?;
            let geometry = if matches!(owner, DocumentOwnerV2::Model) {
                let id = entity.id();
                model_entities.push(entity);
                DocumentGeometryV2::SessionEntity { id }
            } else {
                DocumentGeometryV2::DefinitionEntity { entity }
            };
            objects.push(DocumentObjectV2 {
                id,
                owner,
                layer,
                material,
                material_source,
                mode,
                name,
                geometry,
            });
        }
    }
    Ok((
        DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: native.unit_system,
            metres_per_unit,
            source_omissions: native
                .omitted_tables
                .iter()
                .map(|table| DocumentSourceOmissionV2 {
                    type_code: table.type_code,
                    byte_length: table.byte_length,
                })
                .collect(),
            layers,
            materials,
            groups,
            definitions,
            objects,
            instances,
        },
        model_entities,
    ))
}

/// Read an admitted native model and prepare one exact geometry and document graph
/// transaction. Definition geometry is kept inside its definition, with separate
/// occurrence UUIDs and transforms. No instance is expanded or baked.
pub fn prepare_native_3dm_document(bytes: &[u8]) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    map_native_document(&read_native_3dm(bytes)?)
}

/// Commit the native graph and every eligible model entity together. The retained
/// graph participates in checkpoint/Undo/Redo. The returned native DTO separately
/// retains original source trim charts, cached bounds and the omitted-table inventory;
/// callers should keep the original bytes for native features not represented here.
pub fn import_native_3dm_document_at(
    bytes: &[u8],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<(Native3dmGeometryFile, KernelReplyV2), KernelSessionErrorV2> {
    let native = read_native_3dm(bytes)?;
    let (graph, entities) = map_native_document(&native)?;
    let receipt = session.import_document_atomic_at(expected_revision, graph, entities)?;
    Ok((native, receipt))
}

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
fn class<'a>(parent: Chunk<'a>) -> R<([u8; 16], Chunk<'a>)> {
    let mut r = Read(parent.data);
    let id = r.expect(0x2fffb)?;
    id.check(&[id.data])?;
    let id = id.data.try_into().map_err(|_| bad("invalid class UUID"))?;
    let data = r.expect(CLASS_DATA)?;
    // User-data is not geometry; refuse rather than silently dropping unknown extensions.
    if r.0.starts_with(&0x27ffdu32.to_le_bytes()) {
        return Err(unsupported("class user data"));
    }
    r.end(0x80027fff)?;
    Ok((id, data))
}
fn layer(c: Chunk<'_>) -> R<Native3dmLayer> {
    c.check(&[])?;
    let mut rec = Read(c.data);
    let (id, d) = class(rec.expect(CLASS)?)?;
    rec.done()?;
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
fn object(c: Chunk<'_>, unit: Option<u32>) -> R<Native3dmObject> {
    c.check(&[])?;
    let mut p = Read(c.data);
    let kind = p.expect(0x82000071)?.value;
    let (cl, data) = class(p.expect(CLASS)?)?;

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
    p.end(0x8200007f)?;
    if id == [0; 16] {
        return Err(bad("object missing persistent UUID"));
    }
    let units = unit.ok_or_else(|| bad("missing archive units before geometry"))?;
    let (geometry, source_brep) = if cl == document_metadata::INSTANCE && kind == 4096 {
        (
            Native3dmGeometry::Instance(document_metadata::instance(
                data,
                brep_import::unit_scale(units)?,
            )?),
            None,
        )
    } else if cl == brep_import::CLASS_BREP && kind == 16 {
        let (body, source) = brep_import::body(data, id, units)?;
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
    Ok(Native3dmObject {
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
                            let o = object(n, unit)?;
                            if !ids.insert(o.id) {
                                return Err(bad("duplicate object identity"));
                            }
                            objects.push(o);
                        }
                        (0x10000015, 0x20008031) => {
                            n.check(&[n.data])?;
                            let mut q = Read(n.data);
                            if !(100..=102).contains(&q.i32()?) {
                                return Err(unsupported("units record version"));
                            }
                            let u = q.u32()?;
                            if u == 11 || u == 0 || u > 25 {
                                return Err(unsupported(
                                    "unitless, custom or unknown length units",
                                ));
                            }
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
                omitted_tables.push(Native3dmOmittedTable {
                    type_code: c.tag,
                    byte_length: c.value,
                });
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
mod tests {
    use super::*;
    // Written and reopened with McNeel rhino3dm 9.2.0, File3dm.ToByteArray(Version=8):
    // Unicode layer, quarter arc converted to rational ON_NurbsCurve, 2×2
    // bilinear saddle as a genuine ON_NurbsSurface. Both use mm, not m.
    const SAMPLE: &[u8] = include_bytes!("brep/v2/testdata/w4_nurbs_native.3dm");
    #[test]
    fn io_3dm_v2_reads_mcneel_rational_curve_and_surface() {
        let file = read_native_3dm(SAMPLE).unwrap();
        assert_eq!((file.version, file.unit_system), (80, 2));
        assert_eq!(file.layers.len(), 1);
        assert_eq!(file.layers[0].name, "外墙–NURBS");
        assert_eq!(file.objects.len(), 2);
        assert_eq!(file.layers[0].index, file.objects[0].layer_index);
        assert_ne!(file.objects[0].id, file.objects[1].id);
        let Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) = &file.objects[0].geometry
        else {
            panic!("expected native curve")
        };
        assert_eq!(curve.degree, 2);
        assert!(!curve.closed);
        assert_eq!(curve.control_points.len(), 3);
        assert!((curve.control_points[1].weight - 0.5_f64.sqrt()).abs() < 1e-15);
        assert!(
            (curve.evaluate(curve.knots[3] / 2.)
                - Vec3::new(0.5_f64.sqrt() * 0.001, 0.5_f64.sqrt() * 0.001, 0.))
            .length()
                < 1e-14
        );
        let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) =
            &file.objects[1].geometry
        else {
            panic!("expected native surface")
        };
        assert_eq!(
            (
                surface.degree_u,
                surface.degree_v,
                surface.num_u,
                surface.num_v
            ),
            (1, 1, 2, 2)
        );
        assert!(
            surface
                .evaluate(0.5, 0.5)
                .distance(Vec3::new(0.0025, 0.0015, 0.0005))
                < 1e-17
        );
    }
    #[test]
    fn io_3dm_v2_rejects_layer_cycle_and_missing_parent() {
        let file = read_native_3dm(SAMPLE).unwrap();
        let mut l = file.layers.clone();
        l[0].parent_id = [42; 16];
        assert!(validate_layer_hierarchy(&l).is_err());
        let mut child = l[0].clone();
        child.id = [42; 16];
        child.parent_id = l[0].id;
        l.push(child);
        assert!(validate_layer_hierarchy(&l).is_err());
        l[1].parent_id = [0; 16];
        validate_layer_hierarchy(&l).unwrap();
    }
    #[test]
    fn io_3dm_v2_declares_ancillary_tables_and_refuses_unknown_model_table() {
        let baseline = read_native_3dm(SAMPLE).unwrap();
        assert!(baseline
            .omitted_tables
            .iter()
            .any(|t| t.type_code == 0x10000017 && t.byte_length > 12));
        // A table-framed native archive containing an unknown, NONEMPTY table:
        // one short record followed by an end-of-table marker, intact EOF size.
        let end = SAMPLE.len() - 20;
        assert_eq!(&SAMPLE[end..end + 4], &0x7fffu32.to_le_bytes());
        // An empty application table is not a legitimate opaque plugin record.
        let mut empty_user = SAMPLE[..end].to_vec();
        empty_user.extend(0x10000017u32.to_le_bytes());
        empty_user.extend(12u64.to_le_bytes());
        empty_user.extend(u32::MAX.to_le_bytes());
        empty_user.extend(0u64.to_le_bytes());
        empty_user.extend(&SAMPLE[end..end + 12]);
        empty_user.extend(((SAMPLE.len() + 24) as u64).to_le_bytes());
        assert!(read_native_3dm(&empty_user).is_err());
        let mut b = SAMPLE[..end].to_vec();
        b.extend(0x10000eeeu32.to_le_bytes());
        b.extend(24u64.to_le_bytes());
        b.extend(0x82000011u32.to_le_bytes());
        b.extend(37u64.to_le_bytes());
        b.extend(u32::MAX.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(&SAMPLE[end..end + 12]);
        b.extend(((SAMPLE.len() + 36) as u64).to_le_bytes());
        assert!(
            matches!(read_native_3dm(&b),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("unrecognized archive table"))
        );
    }
    #[test]
    fn io_3dm_v2_refuses_truncation_bad_crc_unrecognized_archive_and_trailing_bytes() {
        for cut in [0, 31, 32, SAMPLE.len() / 2, SAMPLE.len() - 1] {
            assert!(read_native_3dm(&SAMPLE[..cut]).is_err());
        }
        let mut b = SAMPLE.to_vec();
        b.push(0);
        assert!(read_native_3dm(&b).is_err());
        assert!(read_native_3dm(b"TOMO3DM\0private exchange").is_err());
        let mut b = SAMPLE.to_vec();
        let i = b.windows(16).position(|w| w == UUID_CURVE).unwrap();
        b[i + 16] ^= 1;
        assert!(matches!(
            read_native_3dm(&b),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    #[test]
    fn io_3dm_v2_refuses_unknown_geometry_without_partial_result() {
        let mut b = SAMPLE.to_vec();
        let i = b.windows(16).position(|w| w == UUID_SURFACE).unwrap();
        b[i] ^= 0x40;
        let crc = crc32(&[&b[i..i + 16]]);
        b[i + 16..i + 20].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm(&b),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

/// Native OpenNURBS topology, not a polygon soup. Each adjacency is checked
/// in both directions, and each trim's parametric lift must coincide with its
/// source 3D edge in the same orientation over the whole (linear) interval.
mod brep_import {
    use super::*;
    use crate::brep::v2::*;
    use tomo_geom::Plane;
    pub(super) const CLASS_BREP: [u8; 16] = [
        0xc5, 0xdb, 0xb5, 0x60, 0x60, 0xe6, 0xd3, 0x11, 0xbf, 0xe4, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    const LINE: [u8; 16] = [
        0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    const ANON: u32 = 0x40008000;
    #[derive(Copy, Clone)]
    struct Line {
        nurbs: bool,
        a: Vec3,
        b: Vec3,
        domain: [f64; 2],
    }
    fn xyz(r: &mut Read<'_>) -> R<Vec3> {
        Ok(Vec3::new(r.f64()?, r.f64()?, r.f64()?))
    }
    fn dom(r: &mut Read<'_>) -> R<[f64; 2]> {
        let v = [r.f64()?, r.f64()?];
        if v[0] >= v[1] {
            return Err(bad("invalid parameter interval"));
        }
        Ok(v)
    }
    fn idx(r: &mut Read<'_>) -> R<usize> {
        let n = r.u32()? as usize;
        if n > MAX_CVS {
            return Err(bad("B-Rep index or count too large"));
        }
        Ok(n)
    }
    fn list(r: &mut Read<'_>) -> R<Vec<usize>> {
        let n = idx(r)?;
        if n > r.0.len() / 4 {
            return Err(bad("truncated topology index list"));
        }
        (0..n).map(|_| idx(r)).collect()
    }
    fn bool32(r: &mut Read<'_>) -> R<bool> {
        match r.u32()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("invalid orientation flag")),
        }
    }
    fn at<T>(a: &[T], i: usize) -> R<&T> {
        a.get(i)
            .ok_or_else(|| bad("missing B-Rep topology reference"))
    }
    fn slots<T>(raw: Chunk<'_>, mut extract: impl FnMut([u8; 16], Chunk<'_>) -> R<T>) -> R<Vec<T>> {
        let mut p = Read(raw.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("geometry array version"));
        }
        let n = idx(&mut p)?;
        if n > p.0.len() / 16 {
            return Err(bad("truncated geometry array"));
        }
        let mut crc_direct = raw.data[..5].to_vec();
        let mut out = Vec::new();
        for _ in 0..n {
            let b = p.take(4)?;
            crc_direct.extend_from_slice(b);
            if b != 1u32.to_le_bytes() {
                return Err(unsupported("empty geometry slot"));
            }
            let (id, d) = class(p.expect(CLASS)?)?;
            out.push(extract(id, d)?);
        }
        p.done()?;
        raw.check(&[&crc_direct])?;
        Ok(out)
    }
    fn line(id: [u8; 16], d: Chunk<'_>, dim: i32) -> R<Line> {
        if id == UUID_CURVE {
            d.check(&[d.data])?;
            let mut r = Read(d.data);
            let ver = r.byte()?;
            if !matches!(ver, 0x10 | 0x11)
                || r.i32()? != dim
                || r.i32()? != 0
                || r.u32()? != 2
                || r.u32()? != 2
            {
                return Err(unsupported(
                    "edge or trim is not a two-pole polynomial line",
                ));
            }
            r.take(56)?;
            let k = knots(&mut r, 1, 2)?;
            if r.u32()? != 2 {
                return Err(bad("invalid linear NURBS controls"));
            }
            let point = |r: &mut Read<'_>| -> R<Vec3> {
                Ok(Vec3::new(
                    r.f64()?,
                    r.f64()?,
                    if dim == 3 { r.f64()? } else { 0. },
                ))
            };
            let a = point(&mut r)?;
            let b = point(&mut r)?;
            if a == b {
                return Err(bad("zero-length NURBS edge or trim"));
            }
            if ver == 0x11 && r.byte()? > 1 {
                return Err(bad("invalid friendly tag"));
            }
            r.done()?;
            return Ok(Line {
                a,
                b,
                nurbs: true,
                domain: [k[1], k[2]],
            });
        }
        if id != LINE {
            return Err(unsupported("non-line B-Rep edge/trim support"));
        }
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("line archive version"));
        }
        let a = xyz(&mut p)?;
        let b = xyz(&mut p)?;
        let domain = dom(&mut p)?;
        if p.i32()? != dim || a == b || (dim == 2 && (a.z != 0. || b.z != 0.)) {
            return Err(bad("invalid trim/edge line"));
        }
        p.done()?;
        Ok(Line {
            a,
            b,
            domain,
            nurbs: false,
        })
    }
    fn rows<T>(
        raw: Chunk<'_>,
        min_row: usize,
        versions: &[u8],
        mut take: impl FnMut(&mut Read<'_>) -> R<T>,
        tail: impl FnOnce(u8, usize, &mut Read<'_>) -> R<()>,
    ) -> R<Vec<T>> {
        raw.check(&[raw.data])?;
        let mut p = Read(raw.data);
        let ver = p.byte()?;
        if !versions.contains(&ver) {
            return Err(unsupported("topology array version"));
        }
        let n = idx(&mut p)?;
        if n > p.0.len() / min_row {
            return Err(bad("truncated topology array"));
        }
        let mut out = Vec::new();
        for i in 0..n {
            if idx(&mut p)? != i {
                return Err(bad("stored topology index mismatch"));
            }
            out.push(take(&mut p)?);
        }
        tail(ver, n, &mut p)?;
        p.done()?;
        Ok(out)
    }
    struct AffineChart {
        frame: Plane,
        p: Vec3,
        du: Vec3,
        dv: Vec3,
    }
    struct Chart {
        native: Native3dmFaceSupport,
        affine: Option<AffineChart>,
        u: [f64; 2],
        v: [f64; 2],
    }
    impl Chart {
        fn extract(id: [u8; 16], d: Chunk<'_>, scale: f64) -> R<Self> {
            const PLANE: [u8; 16] = [
                0xdf, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22,
                0xf0,
            ];
            if id == PLANE {
                d.check(&[d.data])?;
                let mut r = Read(d.data);
                let ver = r.byte()?;
                if !matches!(ver, 0x10 | 0x11) {
                    return Err(unsupported("plane surface record version"));
                }
                let o = xyz(&mut r)?;
                let x = xyz(&mut r)?;
                let y = xyz(&mut r)?;
                let n = xyz(&mut r)?;
                let eq = xyz(&mut r)?;
                let offset = r.f64()?;
                if eq != n
                    || (eq.dot(o) + offset).abs()
                        > 128. * f64::EPSILON * (eq.dot(o).abs() + offset.abs()).max(1.)
                {
                    return Err(bad("inconsistent native plane equation"));
                }
                let u = dom(&mut r)?;
                let v = dom(&mut r)?;
                let eu = if ver == 0x11 { dom(&mut r)? } else { u };
                let ev = if ver == 0x11 { dom(&mut r)? } else { v };
                r.done()?;
                let base = o * scale;
                let frame = RigidPlacement::try_from(Plane {
                    origin: base,
                    x_axis: x,
                    y_axis: y,
                    normal: n,
                })?
                .frame();
                let p = base + x * (eu[0] * scale) + y * (ev[0] * scale);
                // p is source chart (umin,vmin), not necessarily the native plane origin.
                return Ok(Chart {
                    native: Native3dmFaceSupport::Plane {
                        plane_m: frame,
                        u_domain: u,
                        v_domain: v,
                        u_extents: eu,
                        v_extents: ev,
                    },
                    affine: Some(AffineChart {
                        frame,
                        p,
                        du: x * ((eu[1] - eu[0]) * scale),
                        dv: y * ((ev[1] - ev[0]) * scale),
                    }),
                    u,
                    v,
                });
            }
            let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface: s }) =
                geom(id, d, 8)?
            else {
                return Err(unsupported("non-NURBS face support"));
            };
            if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2) {
                return Err(unsupported("surface lacks affine planar certificate"));
            }
            // A common rational weight is not sufficient: native H / w can
            // round away a nonzero coefficient before this classifier sees it.
            if s.control_points.iter().any(|p| p.weight != 1.) {
                return Err(unsupported(
                    "native bilinear B-Rep support requires all unit weights",
                ));
            }
            let [p0, pv, pu, puv]: [Vec3; 4] = s
                .control_points
                .iter()
                .map(|p| p.pos)
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| bad("bilinear control net"))?;
            let a = pu - p0;
            let b = pv - p0;
            if !write_geometry::exact_bilinear_affine([p0, pv, pu, puv])? {
                // Keep the original tensor-product map. For a bilinear regular
                // surface each constant-u or constant-v trace is exactly a line;
                // the v2 validator separately proves the complete patch regular.
                let u = [s.knots_u[1], s.knots_u[2]];
                let v = [s.knots_v[1], s.knots_v[2]];
                let mut native = s;
                for cp in &mut native.control_points {
                    cp.pos = cp.pos * scale;
                    if ![cp.pos.x, cp.pos.y, cp.pos.z]
                        .into_iter()
                        .all(f64::is_finite)
                    {
                        return Err(bad("non-finite converted support"));
                    }
                }
                if scale != 1. {
                    let cp = &native.control_points;
                    if write_geometry::exact_bilinear_affine([
                        cp[0].pos, cp[1].pos, cp[2].pos, cp[3].pos,
                    ])? {
                        return Err(unsupported(
                            "unit conversion would erase non-affine native B-Rep support",
                        ));
                    }
                }
                return Ok(Chart {
                    native: Native3dmFaceSupport::Nurbs(native),
                    affine: None,
                    u,
                    v,
                });
            }
            let p = p0 * scale;
            let a = a * scale;
            let b = b * scale;
            if ![p.x, p.y, p.z, a.x, a.y, a.z, b.x, b.y, b.z]
                .into_iter()
                .all(f64::is_finite)
            {
                return Err(bad("non-finite affine chart after scaling"));
            }
            let x = a.normalize();
            let normal = a.cross(b).normalize();
            let y = normal.cross(x);
            if normal.length() < 0.99 || !a.length().is_finite() || !b.length().is_finite() {
                return Err(unsupported("degenerate affine support"));
            }
            let mut frame = Plane {
                origin: p,
                x_axis: x,
                y_axis: y,
                normal,
            };
            let u = [s.knots_u[1], s.knots_u[2]];
            let v = [s.knots_v[1], s.knots_v[2]];
            // Canonicalize the orthonormal chart once, not the world-space solid.
            // Two directions specify a CAD plane; its Y axis and projected X
            // are derived. Refuse ill-conditioned frames that cannot settle.
            let mut stable = false;
            for _ in 0..16 {
                let z = frame.normal.normalize();
                let x0 = frame.x_axis.normalize();
                let y = z.cross(x0).normalize();
                let x = y.cross(z);
                let next = Plane {
                    origin: p,
                    x_axis: x,
                    y_axis: y,
                    normal: z,
                };
                if next == frame {
                    stable = true;
                    break;
                }
                frame = next;
            }
            if !stable {
                return Err(unsupported("unstable planar reference directions"));
            }
            let mut native = s;
            for cp in &mut native.control_points {
                cp.pos = cp.pos * scale;
            }
            Ok(Chart {
                native: Native3dmFaceSupport::Nurbs(native),
                affine: Some(AffineChart {
                    frame,
                    p,
                    du: a,
                    dv: b,
                }),
                u,
                v,
            })
        }
        fn lift(&self, q: Vec3) -> R<([f64; 2], Vec3)> {
            if q.x < self.u[0] || q.x > self.u[1] || q.y < self.v[0] || q.y > self.v[1] {
                return Err(bad("trim outside support"));
            }
            let Some(ch) = &self.affine else {
                return match &self.native {
                    Native3dmFaceSupport::Nurbs(s) => Ok(([q.x, q.y], s.evaluate(q.x, q.y))),
                    _ => Err(bad("missing native surface chart")),
                };
            };
            let v = ch.du * ((q.x - self.u[0]) / (self.u[1] - self.u[0]))
                + ch.dv * ((q.y - self.v[0]) / (self.v[1] - self.v[0]));
            Ok(([v.dot(ch.frame.x_axis), v.dot(ch.frame.y_axis)], ch.p + v))
        }
    }
    pub(super) fn unit_scale(u: u32) -> R<f64> {
        crate::brep::v2::session_document::native_document_unit_factor(u)
            .ok_or_else(|| unsupported("B-Rep length unit not mapped to metres"))
    }
    struct V {
        pt: Vec3,
        edges: Vec<usize>,
    }
    struct E {
        crv: usize,
        verts: [usize; 2],
        trims: Vec<usize>,
        range: [f64; 2],
    }
    struct T {
        crv: usize,
        verts: [usize; 2],
        edge: usize,
        rev: bool,
        boundary: bool,
        lp: usize,
        range: [f64; 2],
    }
    struct L {
        trims: Vec<usize>,
        ty: u32,
        face: usize,
    }
    struct F {
        reversed: bool,
        loops: Vec<usize>,
        surf: usize,
    }
    pub(super) fn body(
        d: Chunk<'_>,
        id: [u8; 16],
        unit: u32,
    ) -> R<(BrepBodyV2, Native3dmBrepSource)> {
        let scale = unit_scale(unit)?;
        let mut p = Read(d.data);
        let vers = p.byte()?;
        if !matches!(vers, 0x32 | 0x33) {
            return Err(unsupported("B-Rep record version"));
        }
        let c2 = slots(p.expect(ANON)?, |id, d| line(id, d, 2))?;
        let c3 = slots(p.expect(ANON)?, |id, d| line(id, d, 3))?;
        let charts = slots(p.expect(ANON)?, |id, d| Chart::extract(id, d, scale))?;
        let v = rows(
            p.expect(ANON)?,
            40,
            &[0x10],
            |r| {
                let pt = xyz(r)? * scale;
                let edges = list(r)?;
                let _tol = r.f64()?;
                Ok(V { pt, edges })
            },
            |_, _, _| Ok(()),
        )?;
        let e = rows(
            p.expect(ANON)?,
            64,
            &[0x10],
            |r| {
                let crv = idx(r)?;
                if bool32(r)? {
                    return Err(unsupported("reverse edge proxy"));
                }
                let range = dom(r)?;
                let verts = [idx(r)?, idx(r)?];
                let trims = list(r)?;
                let _tol = r.f64()?;
                if dom(r)? != range {
                    return Err(unsupported("reparametrized edge"));
                }
                Ok(E {
                    crv,
                    verts,
                    trims,
                    range,
                })
            },
            |_, _, _| Ok(()),
        )?;
        let t = rows(
            p.expect(ANON)?,
            132,
            &[0x10],
            |r| {
                let crv = idx(r)?;
                let range = dom(r)?;
                let edge = idx(r)?;
                let verts = [idx(r)?, idx(r)?];
                let rev = bool32(r)?;
                let boundary = match r.u32()? {
                    1 => true,
                    2 => false,
                    _ => return Err(unsupported("singular, seam, or unsupported trim type")),
                };
                let _iso = r.u32()?;
                let lp = idx(r)?;
                r.take(16)?;
                if dom(r)? != range || r.take(32)?.iter().any(|x| *x != 0) {
                    return Err(unsupported("nonstandard trim proxy"));
                }
                r.take(16)?;
                Ok(T {
                    crv,
                    range,
                    edge,
                    verts,
                    rev,
                    boundary,
                    lp,
                })
            },
            |_, _, _| Ok(()),
        )?;
        let l = rows(
            p.expect(ANON)?,
            16,
            &[0x10],
            |r| {
                let trims = list(r)?;
                let ty = r.u32()?;
                let face = idx(r)?;
                Ok(L { trims, ty, face })
            },
            |_, _, _| Ok(()),
        )?;
        let mut face_uuids = Vec::new();
        let f = rows(
            p.expect(ANON)?,
            20,
            &[0x11, 0x12],
            |r| {
                let loops = list(r)?;
                let surf = idx(r)?;
                let reversed = bool32(r)?;
                if r.i32()? != 0 {
                    return Err(unsupported("per-face render material channel"));
                }
                Ok(F {
                    loops,
                    surf,
                    reversed,
                })
            },
            |ver, n, r| {
                let mut seen = BTreeSet::new();
                for _ in 0..n {
                    let uuid = r.bytes::<16>()?;
                    if uuid != [0; 16] && !seen.insert(uuid) {
                        return Err(bad("duplicate source face UUID"));
                    }
                    face_uuids.push(uuid);
                }
                if ver == 0x12 {
                    match r.byte()? {
                        0 => {}
                        1 => return Err(unsupported("per-face colors")),
                        _ => return Err(bad("invalid per-face color flag")),
                    }
                }
                Ok(())
            },
        )?;
        let bbox = p.take(48)?;
        for _ in 0..2 {
            let msh = p.expect(ANON)?;
            if msh.data.len() != f.len() || msh.data.iter().any(|b| *b != 0) {
                return Err(unsupported("attached mesh caches"));
            }
            msh.check(&[msh.data])?;
        }
        let solid = p.take(4)?;
        if !matches!(
            u32::from_le_bytes(solid.try_into().map_err(|_| bad("solid flag"))?),
            0 | 1
        ) {
            return Err(unsupported("open or reversed B-Rep"));
        }
        if vers == 0x33 {
            let region = p.expect(ANON)?;
            if region.data != [1, 0, 0, 0, 1, 0, 0, 0, 0] {
                return Err(unsupported("nonempty region topology"));
            }
            region.check(&[region.data])?;
        }
        p.done()?;
        d.check(&[&[vers], bbox, solid])?;
        if f.is_empty() || v.is_empty() || l.is_empty() || t.is_empty() || e.is_empty() {
            return Err(bad("empty shell"));
        }
        let pr = id.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let key = |kind: &str, i: usize| format!("{pr}:{kind}:{i}");
        let mut body = BrepBodyV2 {
            schema: BrepSchemaV2::V2,
            id: BodyId(pr.clone()),
            placement: RigidPlacement::try_from(Plane::xy())?,
            vertices: vec![],
            edges: vec![],
            coedges: vec![],
            loops: vec![],
            faces: vec![],
            shells: vec![],
        };
        for (i, node) in v.iter().enumerate() {
            let mut seen = BTreeSet::new();
            for &j in &node.edges {
                if !at(&e, j)?.verts.contains(&i) || !seen.insert(j) {
                    return Err(bad("invalid vertex-edge adjacency"));
                }
            }
            if seen.is_empty() {
                return Err(bad("unreferenced vertex"));
            }
            body.vertices.push(Vertex {
                id: VertexId(key("v", i)),
                position: node.pt,
            });
        }
        let normalized = ParameterRange { min: 0., max: 1. };
        for (i, edge) in e.iter().enumerate() {
            let [a, b] = edge.verts;
            if a == b || !at(&v, a)?.edges.contains(&i) || !at(&v, b)?.edges.contains(&i) {
                return Err(bad("edge endpoint back-reference mismatch"));
            }
            let g = at(&c3, edge.crv)?;
            if g.domain != edge.range {
                return Err(unsupported("partially used edge curve"));
            }
            if g.a * scale != v[a].pt || g.b * scale != v[b].pt {
                return Err(bad("edge curve does not meet its declared vertices"));
            }
            let expected = match edge.trims.as_slice() {
                [_] => true,
                [a, b] if a != b => false,
                _ => return Err(bad("non-manifold or duplicate edge uses")),
            };
            if edge.trims.iter().any(|&n| {
                t.get(n)
                    .is_none_or(|t| t.edge != i || t.boundary != expected)
            }) {
                return Err(bad("edge boundary type or trim back-reference mismatch"));
            }
            body.edges.push(Edge {
                id: EdgeId(key("e", i)),
                start: VertexId(key("v", a)),
                end: VertexId(key("v", b)),
                curve: Curve3D::Line {
                    start: v[a].pt,
                    end: v[b].pt,
                },
                domain: normalized,
            });
        }
        let mut neighbor = vec![vec![]; f.len()];
        for (i, tr) in t.iter().enumerate() {
            let edge = at(&e, tr.edge)?;
            if !edge.trims.contains(&i) {
                return Err(bad("trim not in edge back-references"));
            }
            let twin = edge.trims.iter().copied().find(|&j| j != i);
            let lo = at(&l, tr.lp)?;
            if !lo.trims.contains(&i) {
                return Err(bad("trim not in source loop"));
            }
            let face = at(&f, lo.face)?;
            if let Some(j) = twin {
                let other = at(&l, at(&t, j)?.lp)?.face;
                at(&f, other)?;
                neighbor[lo.face].push(other);
            }
            let chart = at(&charts, face.surf)?;
            let g = at(&c2, tr.crv)?;
            if tr.range != g.domain {
                return Err(unsupported("partially used 2D trim"));
            }
            let a = edge.verts[usize::from(tr.rev)];
            let b = edge.verts[usize::from(!tr.rev)];
            // The source reversal is relative to the underlying surface, not its face.
            // On a reversed face material runs against the authored trim.
            let reversed = tr.rev ^ face.reversed;
            if tr.verts != [a, b] {
                return Err(bad("inconsistent native trim endpoints"));
            }
            if let Some(j) = twin {
                let peer = at(&t, j)?;
                let peer_face = at(&f, at(&l, peer.lp)?.face)?;
                if reversed == (peer.rev ^ peer_face.reversed) {
                    return Err(bad("inconsistent material-side twin traversal"));
                }
            }
            if chart.affine.is_none() && g.a.x != g.b.x && g.a.y != g.b.y {
                return Err(unsupported("non-isoparametric trim of a curved surface"));
            }
            let (_, wa) = chart.lift(g.a)?;
            let (_, wb) = chart.lift(g.b)?;
            // Both maps are affine on this closed interval, hence matching
            // endpoints certify the entire lift. Never use display samples.
            let tol = (v[a].pt.distance(v[b].pt) * 1e-12).min(1e-10);
            if !(wa.distance(v[a].pt) <= tol && wb.distance(v[b].pt) <= tol) {
                return Err(bad("trim lift disagrees with its topological edge"));
            }
            let (aa, bb) = if let Some(ch) = &chart.affine {
                let project = |point: Vec3| {
                    let d = point - ch.frame.origin;
                    [d.dot(ch.frame.x_axis), d.dot(ch.frame.y_axis)]
                };
                (project(v[a].pt), project(v[b].pt))
            } else {
                ([g.a.x, g.a.y], [g.b.x, g.b.y])
            };
            let (aa, bb) = if face.reversed { (bb, aa) } else { (aa, bb) };
            body.coedges.push(Coedge {
                id: CoedgeId(key("t", i)),
                edge: EdgeId(key("e", tr.edge)),
                twin: twin.map(|j| CoedgeId(key("t", j))),
                orientation: if reversed {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                },
                pcurve: PCurve2D::Line {
                    start: aa,
                    end: bb,
                    domain: normalized,
                },
            });
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            if seen.insert(i) {
                stack.extend(neighbor[i].iter().copied());
            }
        }
        if seen.len() != f.len() {
            return Err(unsupported(
                "multiple components need separate shell classification",
            ));
        }
        for (i, lp) in l.iter().enumerate() {
            let face = at(&f, lp.face)?;
            if !face.loops.contains(&i) || lp.trims.len() < 3 {
                return Err(bad("invalid loop ownership or arity"));
            }
            let mut seen = BTreeSet::new();
            for &tr in &lp.trims {
                if at(&t, tr)?.lp != i || !seen.insert(tr) {
                    return Err(bad("duplicate or foreign trim"));
                }
            }
            let mut coedges: Vec<_> = lp.trims.iter().map(|&j| CoedgeId(key("t", j))).collect();
            if face.reversed {
                coedges.reverse();
            }
            body.loops.push(Loop {
                id: LoopId(key("l", i)),
                coedges,
            });
        }
        for (i, face) in f.iter().enumerate() {
            let ch = at(&charts, face.surf)?;
            let mut outer = None;
            let mut inner_loops = vec![];
            let mut seen = BTreeSet::new();
            for &j in &face.loops {
                let lp = at(&l, j)?;
                if lp.face != i || !seen.insert(j) {
                    return Err(bad("foreign or duplicate loop"));
                }
                let lid = LoopId(key("l", j));
                match lp.ty {
                    1 => {
                        if outer.replace(lid).is_some() {
                            return Err(bad("multiple outer loops"));
                        }
                    }
                    2 => inner_loops.push(lid),
                    _ => return Err(unsupported("slit or nonstandard loop")),
                }
            }
            if outer.is_none() {
                return Err(bad("missing outer loop"));
            }
            // Store the tight domain of retained trims, not the generally
            // larger rectangle of the untrimmed supporting surface.
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for &j in &face.loops {
                for &k in &l[j].trims {
                    let PCurve2D::Line { start, end, .. } = &body.coedges[k].pcurve else {
                        return Err(unsupported("nonlinear planar trim bounds"));
                    };
                    for n in 0..2 {
                        lo[n] = lo[n].min(start[n]).min(end[n]);
                        hi[n] = hi[n].max(start[n]).max(end[n]);
                    }
                }
            }
            let domain = SurfaceDomain {
                u: ParameterRange {
                    min: lo[0],
                    max: hi[0],
                },
                v: ParameterRange {
                    min: lo[1],
                    max: hi[1],
                },
            };
            body.faces.push(Face {
                id: FaceId(if face_uuids[i] == [0; 16] {
                    key("f", i)
                } else {
                    format!(
                        "{pr}:face:{}",
                        face_uuids[i]
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>()
                    )
                }),
                surface: match (&ch.affine, &ch.native) {
                    (Some(a), _) => Surface3D::Plane { frame: a.frame },
                    (None, Native3dmFaceSupport::Nurbs(s)) => {
                        Surface3D::NurbsSurface { surface: s.clone() }
                    }
                    _ => return Err(bad("missing support transform")),
                },
                orientation: if face.reversed {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                },
                domain,
                outer_loop: outer,
                inner_loops,
            });
        }
        let open = t.iter().any(|tr| tr.boundary);
        if open && solid != 0u32.to_le_bytes() {
            return Err(bad("solid marker contradicts free boundaries"));
        }
        body.shells.push(Shell {
            id: ShellId(key("s", 0)),
            kind: if open {
                ShellKind::Open
            } else {
                ShellKind::Outer
            },
            faces: body.faces.iter().map(|f| f.id.clone()).collect(),
        });
        validate::validate(&body, 1e-9)?;
        // Archive ownership was validated above. Preserve each source 2D basis,
        // its directed parameter interval and original face chart even where the
        // editable v2 equivalent uses a canonical plane in metre coordinates.
        let trims = t
            .iter()
            .map(|tr| {
                let g = &c2[tr.crv];
                let domain = ParameterRange {
                    min: g.domain[0],
                    max: g.domain[1],
                };
                let start = [g.a.x, g.a.y];
                let end = [g.b.x, g.b.y];
                let curve = if g.nurbs {
                    PCurve2D::NurbsCurve {
                        degree: 1,
                        knots: vec![domain.min, domain.min, domain.max, domain.max],
                        control_points: vec![
                            WeightedUv {
                                position: start,
                                weight: 1.,
                            },
                            WeightedUv {
                                position: end,
                                weight: 1.,
                            },
                        ],
                        domain,
                    }
                } else {
                    PCurve2D::Line { start, end, domain }
                };
                Native3dmTrimSource {
                    face_index: l[tr.lp].face,
                    loop_index: tr.lp,
                    edge_index: tr.edge,
                    curve_2d_index: tr.crv,
                    reversed_edge: tr.rev,
                    curve,
                }
            })
            .collect();
        let edges = e
            .iter()
            .map(|e| -> R<_> {
                let g = at(&c3, e.crv)?;
                let domain = ParameterRange {
                    min: e.range[0],
                    max: e.range[1],
                };
                let (a, b) = (g.a * scale, g.b * scale);
                let curve = if g.nurbs {
                    Curve3D::NurbsCurve {
                        curve: NurbsCurve::new(
                            1,
                            vec![domain.min, domain.min, domain.max, domain.max],
                            vec![ControlPoint::new(a, 1.), ControlPoint::new(b, 1.)],
                            false,
                        )?,
                    }
                } else {
                    Curve3D::Line { start: a, end: b }
                };
                Ok(Native3dmEdgeSource {
                    curve_index: e.crv,
                    vertex_indices: e.verts,
                    domain,
                    curve,
                })
            })
            .collect::<R<Vec<_>>>()?;
        let source = Native3dmBrepSource {
            face_reversed: f.iter().map(|face| face.reversed).collect(),
            edges,
            supports: charts.into_iter().map(|ch| ch.native).collect(),
            face_surface_indices: f.iter().map(|x| x.surf).collect(),
            trims,
        };
        Ok((body, source))
    }

    #[cfg(test)]
    mod affine_native_classification_tests {
        use super::*;

        fn classify_scaled(raw: &[u8], scale: f64) -> R<Chart> {
            let mut r = Read(raw);
            let (id, d) = class(r.expect(CLASS)?)?;
            assert_eq!(id, UUID_SURFACE);
            r.done()?;
            Chart::extract(id, d, scale)
        }

        fn classify(raw: &[u8]) -> R<Chart> {
            classify_scaled(raw, 1.)
        }

        #[test]
        fn native_chart_refuses_nonunit_brep_support_and_nonaffine_unit_collapse() {
            let rational = include_bytes!(
                "io_3dm_v2/affine_predicate_fixtures/nonunit-rational-brep-support.bin"
            );
            let mut r = Read(rational);
            let (id, d) = class(r.expect(CLASS).unwrap()).unwrap();
            let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) =
                geom(id, d, 8).unwrap()
            else {
                panic!("standalone rational NURBS route was changed");
            };
            assert!(surface.control_points.iter().all(|c| {
                c.weight == 3. && c.pos.z.to_bits() == (1.0f64 / 3.).to_bits()
            }));
            assert!(matches!(
                classify(rational),
                Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("unit weights")
            ));

            let unit_sensitive = include_bytes!(
                "io_3dm_v2/affine_predicate_fixtures/units-collapse-nonaffine-mm.bin"
            );
            assert!(classify(unit_sensitive).unwrap().affine.is_none());
            assert!(matches!(
                classify_scaled(unit_sensitive, unit_scale(2).unwrap()),
                Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("erase non-affine")
            ));
        }

        #[test]
        fn native_chart_exact_affine_planes_are_not_inferred_from_rounded_differences() {
            let original = include_bytes!("io_3dm_v2/affine_predicate_fixtures/affine.bin");
            let c = classify(original).unwrap();
            assert!(
                c.affine.is_some(),
                "exact affine control net must stay supported"
            );
            assert_eq!((c.u, c.v), ([-2., 3.], [1., 7.]));

            let tiny = include_bytes!("io_3dm_v2/affine_predicate_fixtures/tiny-warp.bin");
            let clear = include_bytes!("io_3dm_v2/affine_predicate_fixtures/clear-warp.bin");
            let trapezoid = include_bytes!(
                "io_3dm_v2/affine_predicate_fixtures/planar-nonaffine-trapezoid.bin"
            );
            for authored in [tiny.as_slice(), clear.as_slice(), trapezoid.as_slice()] {
                let c = classify(authored).unwrap();
                assert!(
                    c.affine.is_none(),
                    "non-affine native support must not enter the plane branch"
                );
                let Native3dmFaceSupport::Nurbs(s) = c.native else {
                    panic!("original exact tensor class was lost");
                };
                assert_eq!((s.domain_u(), s.domain_v()), ((-2., 3.), (1., 7.)));
            }
            let c = classify(tiny).unwrap();
            let Native3dmFaceSupport::Nurbs(s) = c.native else {
                panic!("tiny native warp flattened")
            };
            assert_eq!(
                s.control_points[0].pos.z.to_bits(),
                (2.0f64).powi(-54).to_bits()
            );
        }
    }
}
#[cfg(test)]
mod brep_tests {
    use super::*;
    use crate::brep::v2::{measure, validate};
    const FILE: &[u8] = include_bytes!("brep/v2/testdata/w4_topology_native.3dm");
    // McNeel rhino3dm 9.2.0, Brep.CreateTrimmedPlane(plane, closed polygon),
    // ToByteArray(Version=8) and independent FromByteArray re-open; 1 face / 4
    // edges / 4 vertices, valid open B-Rep. The .3dm is sanitized native data.
    #[test]
    fn io_3dm_v2_trimmed_open_plane_has_four_free_edges() {
        use crate::brep::v2::{ShellKind, Surface3D};
        let file =
            read_native_3dm(include_bytes!("brep/v2/testdata/p2b_trimmed_native.3dm")).unwrap();
        let Native3dmGeometry::Body(b) = &file.objects[0].geometry else {
            panic!("missing trimmed sheet")
        };
        validate::validate(b, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        assert_eq!((b.faces.len(), b.coedges.len(), b.edges.len()), (1, 4, 4));
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        assert!(matches!(b.faces[0].surface, Surface3D::Plane { .. }));
        assert_eq!(b.vertices[0].position, Vec3::new(-0.5, 0.025, 0.));
        let original = file.objects[0].source_brep.as_ref().unwrap();
        assert!(matches!(
            original.supports[0],
            Native3dmFaceSupport::Plane { .. }
        ));
        assert_eq!(original.face_surface_indices, vec![0]);
        let crate::brep::v2::PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } = &original.trims[0].curve
        else {
            panic!("native two-pole trim was discarded")
        };
        assert_eq!(
            (*degree, knots.len(), control_points[0].position),
            (1, 4, [-500., 25.])
        );
        assert_eq!(control_points[1].position, [1700., 50.]);
        assert_eq!(knots[2], domain.max);
        assert!((domain.max - 2200.1420408691797).abs() < 1e-10);
    }
    #[test]
    fn io_3dm_v2_preserves_real_nonplanar_nurbs_face() {
        use crate::brep::v2::{PCurve2D, ShellKind, Surface3D};
        // Independent ON_Brep from native NurbsSurface.ToBrep, non-unit/wrapped
        // domains [-2,3] × [1,7], four separate authored trim/edge curves.
        let f = read_native_3dm(include_bytes!(
            "brep/v2/testdata/p2b_saddle_sheet_native.3dm"
        ))
        .unwrap();
        let Native3dmGeometry::Body(b) = &f.objects[0].geometry else {
            panic!("lost face")
        };
        validate::validate(b, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
            panic!("saddle flattened")
        };
        assert_eq!(
            (surface.domain_u(), surface.domain_v()),
            ((-2., 3.), (1., 7.))
        );
        assert_eq!(surface.evaluate(0.5, 4.), Vec3::new(1.5, 2.5, 0.25));
        let src = f.objects[0].source_brep.as_ref().unwrap();
        assert_eq!(src.trims.len(), 4);
        assert!(src
            .trims
            .iter()
            .all(|t| matches!(t.curve, PCurve2D::NurbsCurve { .. })));
        assert_eq!(src.edges.len(), 4);
        assert!(src.edges.iter().all(|e|matches!(&e.curve,Curve3D::NurbsCurve{curve} if curve.degree==1 && curve.domain()==(e.domain.min,e.domain.max))));
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        assert_eq!(b.coedges.len(), 4);
    }
    #[test]
    fn io_3dm_v2_shared_edges_real_on_brep() {
        let file = read_native_3dm(FILE).unwrap();
        let Native3dmGeometry::Body(b) = &file.objects[0].geometry else {
            panic!("expected exact solid")
        };
        assert_eq!(
            (
                b.shells.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len(),
                b.edges.len(),
                b.vertices.len()
            ),
            (1, 6, 6, 24, 12, 8)
        );
        let source = file.objects[0].source_brep.as_ref().unwrap();
        assert_eq!((source.trims.len(), source.supports.len()), (24, 6));
        assert!(source
            .supports
            .iter()
            .all(|s| matches!(s, Native3dmFaceSupport::Nurbs(_))));
        validate::validate(b, 1e-9).unwrap();
        let m = measure::measure(b).unwrap();
        assert!((m.volume - 60.).abs() < 1e-10);
        // Source vectors in m: (3,0,0), (4,4,0), (0,5,5). The public
        // fixture is an oblique solid in millimetres, not a canned axis box.
        let area = 2. * (12. + 15. * 2_f64.sqrt() + 20. * 3_f64.sqrt());
        assert!((m.area - area).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(4.5, 6.5, 5.5)) < 1e-10);
        assert_eq!(b.vertices[0].position, Vec3::new(1., 2., 3.));
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2},
            session::KernelSessionV2,
        };
        let mut session = KernelSessionV2::new("native-3dm-read").unwrap();
        let eid = EntityIdV2(b.id.0.clone());
        session
            .execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(b).unwrap(),
            })
            .unwrap();
        assert_eq!(session.body(&eid).unwrap(), b);
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(session.body(&eid).is_err());
        session.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(session.body(&eid).unwrap(), b);
        use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(b, schema).unwrap();
            assert!(text.contains("ADVANCED_FACE"));
            let re = read_step(&text).unwrap();
            let mass = measure::measure(&re).unwrap();
            assert!((mass.volume - m.volume).abs() < 1e-9);
            assert_eq!(re.edges.len(), 12);
        }
    }
    #[test]
    fn io_3dm_v2_rejects_unmapped_face_material_instead_of_dropping_it() {
        let mut bytes = FILE.to_vec();
        let k = bytes
            .windows(16)
            .position(|w| w == brep_import::CLASS_BREP)
            .unwrap()
            + 32;
        let base = k + 1;
        let mut r = Read(&bytes[base..]);
        let n = r.0.len();
        for _ in 0..7 {
            r.expect(0x40008000).unwrap();
        }
        let data = base + n - r.0.len() + 12;
        let ch = r.expect(0x40008000).unwrap();
        let size = ch.data.len();
        let mut faces = Read(ch.data);
        faces.take(5 + 4).unwrap();
        let loops = faces.u32().unwrap() as usize;
        faces.take(loops * 4 + 4 + 4).unwrap();
        let field = data + size - faces.0.len();
        bytes[field..field + 4].copy_from_slice(&2i32.to_le_bytes());
        let crc = crc32(&[&bytes[data..data + size]]);
        bytes[data + size..data + size + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(
            matches!(read_native_3dm(&bytes),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("per-face render material"))
        );
    }
    #[test]
    fn io_3dm_v2_detects_real_trim_twin_corruption_even_with_valid_crc() {
        let mut file = FILE.to_vec();
        // Locate the native B-Rep class using its binary UUID, then traverse the
        // chunk structure rather than relying on a byte offset within the fixture.
        let u = file
            .windows(16)
            .position(|w| w == brep_import::CLASS_BREP)
            .unwrap();
        let start = u + 32;
        let original = &file[start..];
        let mut r = Read(&original[1..]);
        for _ in 0..5 {
            r.expect(0x40008000).unwrap();
        }
        let pos = start + original.len() - r.0.len();
        let child = r.expect(0x40008000).unwrap();
        let n = child.data.len();
        let data = pos + 12;
        // first trim: index, 2D curve id, domain, edge id, endpoints, reverse flag.
        file[data + 5 + 36..data + 5 + 40].copy_from_slice(&1u32.to_le_bytes());
        let crc = crc32(&[&file[data..data + n]]);
        file[data + n..data + n + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm(&file),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
}

/// Native model tables and assignments. Geometry and instance occurrences are
/// deliberately separate: inserting a block never duplicates its definition.
mod document_metadata {
    use super::*;
    use std::collections::BTreeMap;

    pub type ArchiveUuid = [u8; 16];
    const ANON: u32 = 0x40008000;
    const NIL: ArchiveUuid = [0; 16];
    const MATERIAL: ArchiveUuid = [
        188, 219, 181, 96, 96, 230, 211, 17, 191, 228, 0, 16, 131, 1, 34, 240,
    ];
    const GROUP: ArchiveUuid = [
        151, 159, 29, 114, 69, 54, 196, 68, 139, 230, 178, 207, 105, 125, 37, 206,
    ];
    const DEFINITION: ArchiveUuid = [
        246, 191, 248, 38, 24, 38, 127, 65, 161, 88, 21, 61, 100, 169, 73, 137,
    ];
    pub(super) const INSTANCE: ArchiveUuid = [
        56, 182, 207, 249, 212, 185, 64, 67, 135, 227, 197, 110, 120, 101, 217, 106,
    ];
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmGroup {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmMaterial {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
        pub plugin_id: ArchiveUuid,
        /// Raw ON_Color bytes: RGB followed by transparency (zero is opaque).
        pub ambient: [u8; 4],
        pub diffuse: [u8; 4],
        pub emission: [u8; 4],
        pub specular: [u8; 4],
        pub reflection: [u8; 4],
        pub transparent: [u8; 4],
        pub ior: f64,
        pub reflectivity: f64,
        pub shine: f64,
        pub transparency: f64,
        pub shareable: bool,
        pub disable_lighting: bool,
        pub fresnel: bool,
        pub reflection_glossiness: f64,
        pub refraction_glossiness: f64,
        pub fresnel_ior: f64,
        pub render_material_id: ArchiveUuid,
        pub use_texture_alpha: bool,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmBlock {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
        pub description: String,
        pub url: String,
        pub url_tag: String,
        pub units: u32,
        pub metres_per_unit: f64,
        pub custom_unit_name: String,
        /// The archived bounding-box cache, including native unset sentinels. Not authoritative geometry.
        pub archive_bounds: [f64; 6],
        pub members: Vec<ArchiveUuid>,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmInstance {
        pub definition_id: ArchiveUuid,
        /// Original affine matrix, before converting its translation into metres.
        pub archive_transform: [[f64; 4]; 4],
        /// Row-major affine mapping between kernel metre coordinate systems.
        pub transform: [[f64; 4]; 4],
        pub archive_bounds: [f64; 6],
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
    pub enum Native3dmMaterialSource {
        #[default]
        Layer,
        Object,
        Parent,
    }
    #[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
    pub struct Native3dmAttributes {
        pub name: String,
        pub material_index: Option<i32>,
        pub material_source: Native3dmMaterialSource,
        /// Native ON::object_mode value: 0 normal, 1 hidden, 2 locked, 3 definition member.
        pub mode: u8,
        pub group_indices: Vec<i32>,
    }
    #[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
    pub struct Native3dmMetadata {
        pub materials: Vec<Native3dmMaterial>,
        pub groups: Vec<Native3dmGroup>,
        pub blocks: Vec<Native3dmBlock>,
    }
    fn flag(p: &mut Read<'_>) -> R<bool> {
        match p.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("invalid boolean")),
        }
    }
    fn ver(p: &mut Read<'_>) -> R<()> {
        if p.u32()? == 1 && p.u32()? == 0 {
            Ok(())
        } else {
            Err(unsupported("metadata chunk version"))
        }
    }
    fn nonnil(p: &mut Read<'_>) -> R<ArchiveUuid> {
        let id = p.bytes()?;
        if id == NIL {
            Err(bad("missing component id"))
        } else {
            Ok(id)
        }
    }
    fn index(p: &mut Read<'_>) -> R<i32> {
        let n = p.i32()?;
        if n < 0 {
            Err(bad("negative component index"))
        } else {
            Ok(n)
        }
    }
    fn string(p: &mut Read<'_>) -> R<String> {
        let n = p.u32()? as usize;
        if n == 0 {
            return Ok(String::new());
        }
        if n > 65536 {
            return Err(unsupported("metadata name exceeds limit"));
        }
        let raw = p.take(n * 2)?;
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        if units.last() != Some(&0) || units[..n - 1].contains(&0) {
            return Err(bad("metadata string terminator"));
        }
        String::from_utf16(&units[..n - 1]).map_err(|_| bad("invalid metadata text"))
    }
    fn bounds(p: &mut Read<'_>) -> R<[f64; 6]> {
        let mut q = [0.; 6];
        for x in &mut q {
            *x = p.f64()?
        }
        Ok(q)
    }
    fn wrapped<'a>(record: Chunk<'a>, uuid: ArchiveUuid) -> R<Chunk<'a>> {
        record.check(&[])?;
        let mut r = Read(record.data);
        let (id, data) = class(r.expect(CLASS)?)?;
        r.done()?;
        if id != uuid {
            return Err(unsupported("unexpected metadata class"));
        }
        Ok(data)
    }
    fn one_nested<'a>(d: Chunk<'a>) -> R<Chunk<'a>> {
        let mut a = Read(d.data);
        let child = a.expect(ANON)?;
        a.done()?;
        d.check(&[])?;
        Ok(child)
    }
    fn group(c: Chunk<'_>) -> R<Native3dmGroup> {
        let d = wrapped(c, GROUP)?;
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x11 {
            return Err(unsupported("group wire version"));
        }
        let index = index(&mut p)?;
        let name = string(&mut p)?;
        let id = nonnil(&mut p)?;
        p.done()?;
        Ok(Native3dmGroup { id, index, name })
    }
    fn material(c: Chunk<'_>) -> R<Native3dmMaterial> {
        let payload = wrapped(c, MATERIAL)?;
        if payload.data.first() == Some(&0x20) {
            return Err(unsupported("legacy material encoding"));
        }
        let d = one_nested(payload)?;
        let mut p = Read(d.data);
        ver(&mut p)?;
        let identity = p.expect(ANON)?;
        identity.check(&[identity.data])?;
        let mut ident = Read(identity.data);
        ver(&mut ident)?;
        let mask = ident.u32()?;
        if mask != 5 && mask != 13 {
            return Err(unsupported("material identity layout"));
        }
        let id = nonnil(&mut ident)?;
        let index = index(&mut ident)?;
        let name = if mask & 8 != 0 {
            string(&mut ident)?
        } else {
            String::new()
        };
        ident.done()?;
        let start = p.0;
        let plugin_id = p.bytes()?;
        let ambient = p.bytes()?;
        let diffuse = p.bytes()?;
        let emission = p.bytes()?;
        let specular = p.bytes()?;
        let reflection = p.bytes()?;
        let transparent = p.bytes()?;
        let ior = p.f64()?;
        let reflectivity = p.f64()?;
        let shine = p.f64()?;
        let transparency = p.f64()?;
        let pretex = &start[..start.len() - p.0.len()];
        let textures = p.expect(ANON)?;
        let mut t = Read(textures.data);
        ver(&mut t)?;
        if t.u32()? != 0 {
            return Err(unsupported("textured material"));
        }
        t.done()?;
        textures.check(&[textures.data])?;
        let tail = p.0;
        if p.u32()? != 0 {
            return Err(unsupported("material channel mappings"));
        }
        let shareable = flag(&mut p)?;
        let disable_lighting = flag(&mut p)?;
        let fresnel = flag(&mut p)?;
        let reflection_glossiness = p.f64()?;
        let refraction_glossiness = p.f64()?;
        let fresnel_ior = p.f64()?;
        let render_material_id = p.bytes()?;
        let use_texture_alpha = flag(&mut p)?;
        if render_material_id != NIL || plugin_id != NIL {
            return Err(unsupported("external render material"));
        }
        p.done()?;
        d.check(&[&d.data[..8], pretex, tail])?;
        Ok(Native3dmMaterial {
            id,
            index,
            name,
            plugin_id,
            ambient,
            diffuse,
            emission,
            specular,
            reflection,
            transparent,
            ior,
            reflectivity,
            shine,
            transparency,
            shareable,
            disable_lighting,
            fresnel,
            reflection_glossiness,
            refraction_glossiness,
            fresnel_ior,
            render_material_id,
            use_texture_alpha,
        })
    }
    fn block(c: Chunk<'_>) -> R<Native3dmBlock> {
        let payload = wrapped(c, DEFINITION)?;
        if payload.data.first().is_some_and(|b| *b >> 4 == 1) {
            return Err(unsupported("legacy block definition encoding"));
        }
        let d = one_nested(payload)?;
        let mut p = Read(d.data);
        ver(&mut p)?;
        let idc = p.expect(0x40008002)?;
        idc.check(&[idc.data])?;
        let mut i = Read(idc.data);
        ver(&mut i)?;
        if i.byte()? != 0 || i.byte()? != 1 {
            return Err(unsupported("definition component attributes"));
        }
        let id = nonnil(&mut i)?;
        if i.byte()? != 0 || i.byte()? != 1 {
            return Err(unsupported("definition component index"));
        }
        let index = index(&mut i)?;
        if i.byte()? != 1 {
            return Err(unsupported("unnamed block definition"));
        }
        let name = string(&mut i)?;
        i.done()?;
        let type_start = p.0;
        if p.u32()? != 1 {
            return Err(unsupported("non-static or linked instance definition"));
        }
        let unit = p.expect(ANON)?;
        unit.check(&[unit.data])?;
        let mut u = Read(unit.data);
        ver(&mut u)?;
        let units = u.u32()?;
        let metres_per_unit = u.f64()?;
        let custom_unit_name = string(&mut u)?;
        u.done()?;
        if metres_per_unit <= 0. || units > 25 {
            return Err(bad("invalid definition unit system"));
        }
        let tail = p.0;
        let description = string(&mut p)?;
        let url = string(&mut p)?;
        let url_tag = string(&mut p)?;
        let archive_bounds = bounds(&mut p)?;
        if !flag(&mut p)? {
            return Err(unsupported("external definition geometry"));
        }
        let n = p.u32()? as usize;
        if n == 0 || n > 1_000_000 || n > p.0.len() / 16 {
            return Err(bad("definition member length"));
        }
        let mut members = Vec::with_capacity(n);
        let mut seen = BTreeSet::new();
        for _ in 0..n {
            let id = nonnil(&mut p)?;
            if !seen.insert(id) {
                return Err(bad("duplicate definition member"));
            }
            members.push(id)
        }
        if flag(&mut p)? {
            return Err(unsupported("external definition dependency"));
        }
        p.done()?;
        d.check(&[&d.data[..8], &type_start[..4], tail])?;
        Ok(Native3dmBlock {
            id,
            index,
            name,
            description,
            url,
            url_tag,
            units,
            metres_per_unit,
            custom_unit_name,
            archive_bounds,
            members,
        })
    }
    pub(super) fn instance(d: Chunk<'_>, scale: f64) -> R<Native3dmInstance> {
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("instance reference version"));
        }
        let definition_id = nonnil(&mut p)?;
        let mut transform = [[0.; 4]; 4];
        for row in &mut transform {
            for v in row {
                *v = p.f64()?
            }
        }
        if transform[3] != [0., 0., 0., 1.] {
            return Err(unsupported("projective instance transform"));
        }
        // Admit only provably invertible affine transforms. Cancellation, overflow and
        // underflow exit explicitly; never bake an uncertain occurrence into geometry.
        let archive_transform = transform;
        // Keep the determinant forward-error bound applicable even for highly
        // non-uniform matrices. A tiny pair that rounds to zero could otherwise
        // be multiplied by a large third value and mask exact cancellation.
        let triple = |u: f64, v: f64, w: f64| -> R<f64> {
            if u == 0. || v == 0. || w == 0. {
                return Ok(0.);
            }
            let uv = u * v;
            let product = uv * w;
            if !uv.is_normal() || !product.is_normal() {
                return Err(unsupported("uncertifiable instance determinant"));
            }
            Ok(product)
        };
        let [a, b, c, _] = transform;
        let terms = [
            triple(a[0], b[1], c[2])?,
            triple(a[1], b[2], c[0])?,
            triple(a[2], b[0], c[1])?,
            -triple(a[0], b[2], c[1])?,
            -triple(a[1], b[0], c[2])?,
            -triple(a[2], b[1], c[0])?,
        ];
        let sum: f64 = terms.iter().copied().sum();
        let magnitude: f64 = terms.iter().map(|v| v.abs()).sum();
        if !magnitude.is_finite()
            || sum.abs() <= 16. * f64::EPSILON * magnitude
            || magnitude < f64::MIN_POSITIVE
        {
            return Err(unsupported("singular or uncertifiable instance transform"));
        }
        for row in &mut transform[..3] {
            let t = row[3] * scale;
            if !t.is_finite() || (row[3] != 0. && t == 0.) {
                return Err(bad("instance translation conversion overflow/underflow"));
            }
            row[3] = t
        }
        let archive_bounds = bounds(&mut p)?;
        p.done()?;
        Ok(Native3dmInstance {
            definition_id,
            archive_transform,
            transform,
            archive_bounds,
        })
    }
    pub(super) fn attributes(p: &mut Read<'_>) -> R<Native3dmAttributes> {
        let mut a = Native3dmAttributes::default();
        let mut prev = 0;
        loop {
            let k = p.byte()?;
            if k == 0 {
                break;
            }
            if k <= prev {
                return Err(bad("repeated/unordered object attribute"));
            }
            prev = k;
            match k {
                1 => a.name = string(p)?,
                4 => a.material_index = Some(index(p)?),
                12 => {
                    a.mode = p.byte()?;
                    if a.mode > 3 {
                        return Err(unsupported("object mode"));
                    }
                }
                16 => {
                    a.material_source = match p.byte()? {
                        0 => Native3dmMaterialSource::Layer,
                        1 => Native3dmMaterialSource::Object,
                        3 => Native3dmMaterialSource::Parent,
                        _ => return Err(unsupported("object material source")),
                    }
                }
                18 => {
                    let n = p.u32()? as usize;
                    if n > 1_000_000 || n > p.0.len() / 4 {
                        return Err(bad("group list length"));
                    }
                    let mut seen = BTreeSet::new();
                    for _ in 0..n {
                        let i = index(p)?;
                        if !seen.insert(i) {
                            return Err(bad("duplicate group assignment"));
                        }
                        a.group_indices.push(i)
                    }
                }
                _ => return Err(unsupported("unhandled object attribute tag")),
            }
        }
        Ok(a)
    }
    pub(super) fn read_table(c: Chunk<'_>, m: &mut Native3dmMetadata) -> R<()> {
        let mut t = Read(c.data);
        loop {
            let n = t.chunk()?;
            if n.tag == TABLE_END {
                if n.value != 0 {
                    return Err(bad("invalid metadata table end"));
                }
                return t.done();
            }
            match (c.tag, n.tag) {
                (0x10000010, 0x20008040) => m.materials.push(material(n)?),
                (0x10000018, 0x20008073) => m.groups.push(group(n)?),
                (0x10000021, 0x20008076) => m.blocks.push(block(n)?),
                _ => return Err(unsupported("unknown metadata table entry")),
            }
        }
    }
    pub(super) fn validate(
        m: &Native3dmMetadata,
        layers: &[Native3dmLayer],
        objects: &[Native3dmObject],
        ids: &mut BTreeSet<ArchiveUuid>,
    ) -> R<()> {
        let mut materials = BTreeSet::new();
        let mut groups = BTreeSet::new();
        let mut block_ids = BTreeSet::new();
        let mut block_indices = BTreeSet::new();
        for x in &m.materials {
            if !materials.insert(x.index) || !ids.insert(x.id) {
                return Err(bad("duplicate material identity"));
            }
        }
        for x in &m.groups {
            if !groups.insert(x.index) || !ids.insert(x.id) {
                return Err(bad("duplicate group identity"));
            }
        }
        for b in &m.blocks {
            if !block_ids.insert(b.id) || !ids.insert(b.id) || !block_indices.insert(b.index) {
                return Err(bad("duplicate block identity"));
            }
        }
        for l in layers {
            if l.material_index.is_some_and(|i| !materials.contains(&i)) {
                return Err(bad("unknown layer material"));
            }
        }
        let by_id: BTreeMap<_, _> = objects.iter().map(|o| (o.id, o)).collect();
        let mut owned = BTreeSet::new();
        let mut dependencies = BTreeMap::<ArchiveUuid, BTreeSet<ArchiveUuid>>::new();
        let mut parents = BTreeMap::<ArchiveUuid, Vec<ArchiveUuid>>::new();
        for b in &m.blocks {
            let mut dep = BTreeSet::new();
            for id in &b.members {
                let obj = by_id
                    .get(id)
                    .ok_or_else(|| bad("missing definition member"))?;
                if obj.attributes.mode != 3 || !owned.insert(*id) {
                    return Err(bad("invalid or multiply owned definition member"));
                }
                if let Native3dmGeometry::Instance(i) = &obj.geometry {
                    if dep.insert(i.definition_id) {
                        parents.entry(i.definition_id).or_default().push(b.id)
                    }
                }
            }
            dependencies.insert(b.id, dep);
        }
        for o in objects {
            let a = &o.attributes;
            if (a.mode == 3) != owned.contains(&o.id) {
                return Err(bad("unowned definition object"));
            }
            if a.material_index.is_some_and(|i| !materials.contains(&i))
                || a.group_indices.iter().any(|g| !groups.contains(g))
            {
                return Err(bad("unknown object material/group"));
            }
            if let Native3dmGeometry::Instance(i) = &o.geometry {
                if !block_ids.contains(&i.definition_id) {
                    return Err(bad("unknown instance definition"));
                }
            }
        }
        let mut ready: Vec<_> = dependencies
            .iter()
            .filter_map(|(k, v)| v.is_empty().then_some(*k))
            .collect();
        let mut resolved = 0;
        while let Some(k) = ready.pop() {
            resolved += 1;
            if let Some(pp) = parents.get(&k) {
                for parent in pp {
                    let d = dependencies
                        .get_mut(parent)
                        .ok_or_else(|| bad("invalid block graph"))?;
                    d.remove(&k);
                    if d.is_empty() {
                        ready.push(*parent)
                    }
                }
            }
        }
        if resolved != m.blocks.len() {
            return Err(bad("cyclic block graph"));
        }
        Ok(())
    }
}
pub use document_metadata::{
    Native3dmAttributes, Native3dmBlock, Native3dmGroup, Native3dmInstance, Native3dmMaterial,
    Native3dmMaterialSource, Native3dmMetadata,
};

#[cfg(test)]
mod metadata_tests {
    use super::*;
    // Independently written and reopened with McNeel rhino3dm 9.2.0,
    // File3dm.ToByteArray(version=8); contains no local paths.
    const FILE: &[u8] = include_bytes!("brep/v2/testdata/p2b_native_metadata.3dm");
    #[test]
    fn p2b_3dm_meta_preserves_material_group_definition_and_occurrence() {
        let f = read_native_3dm(FILE).unwrap();
        assert_eq!(
            (
                f.objects.len(),
                f.metadata.materials.len(),
                f.metadata.groups.len(),
                f.metadata.blocks.len()
            ),
            (3, 1, 1, 1)
        );
        let m = &f.metadata.materials[0];
        assert_eq!(
            (m.name.as_str(), m.diffuse, m.shine, m.transparency),
            ("Brick", [17, 85, 119, 0], 46., 0.25)
        );
        assert_eq!(f.layers[0].material_index, Some(m.index));
        let g = &f.metadata.groups[0];
        assert_eq!(g.name, "Facade");
        let prof = f
            .objects
            .iter()
            .find(|o| o.attributes.name == "Profile")
            .unwrap();
        assert_eq!(prof.attributes.group_indices, [g.index]);
        assert_eq!(prof.attributes.material_index, Some(m.index));
        assert_eq!(
            prof.attributes.material_source,
            Native3dmMaterialSource::Object
        );
        let b = &f.metadata.blocks[0];
        assert_eq!(
            (b.name.as_str(), b.description.as_str()),
            ("Unit", "Exact curve cell")
        );
        assert_eq!(
            b.members,
            [f.objects
                .iter()
                .find(|o| o.attributes.mode == 3)
                .unwrap()
                .id]
        );
        let o = f
            .objects
            .iter()
            .find(|o| o.attributes.name == "Cell occurrence")
            .unwrap();
        let Native3dmGeometry::Instance(i) = &o.geometry else {
            panic!("expected reference, not flattened geometry")
        };
        assert_eq!(i.definition_id, b.id);
        assert_eq!(
            i.transform,
            [
                [1., 0., 0., 7.],
                [0., 1., 0., 8.],
                [0., 0., 1., 9.],
                [0., 0., 0., 1.]
            ]
        );
    }
    #[test]
    fn p2b_3dm_meta_converts_instance_translation_not_basis_on_mm_import() {
        // Retag only the document unit setting and recompute its native checksum.
        let mut bytes = FILE.to_vec();
        let mut r = Read(&FILE[32..]);
        r.expect(1).unwrap();
        let settings = loop {
            let t = r.chunk().unwrap();
            if t.tag == 0x10000015 {
                break t;
            }
        };
        let mut row = Read(settings.data);
        let u = loop {
            let c = row.chunk().unwrap();
            if c.tag == 0x20008031 {
                break c;
            }
        };
        let off = u.data.as_ptr() as usize - FILE.as_ptr() as usize;
        assert_eq!(
            u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()),
            4
        );
        bytes[off + 4..off + 8].copy_from_slice(&2u32.to_le_bytes());
        let end = off + u.data.len();
        let crc = crc32(&[&bytes[off..end]]);
        bytes[end..end + 4].copy_from_slice(&crc.to_le_bytes());
        let doc = read_native_3dm(&bytes).unwrap();
        let Native3dmGeometry::Instance(i) = &doc
            .objects
            .iter()
            .find(|o| o.attributes.name == "Cell occurrence")
            .unwrap()
            .geometry
        else {
            panic!("expected occurrence")
        };
        assert_eq!(i.archive_transform[0][3], 7.);
        assert_eq!(
            i.transform,
            [
                [1., 0., 0., 7. * 0.001],
                [0., 1., 0., 8. * 0.001],
                [0., 0., 1., 9. * 0.001],
                [0., 0., 0., 1.]
            ]
        );
    }
    // Replace fixed-size bytes within an object's leaf chunk, maintaining its
    // native CRC. Ancestors exclude nested chunk contents from their CRC.
    fn mutate_leaf(file: &[u8], old: &[u8], new: &[u8], tag: u32) -> Vec<u8> {
        assert_eq!(old.len(), new.len());
        let mut r = file.to_vec();
        let hits: Vec<_> = r
            .windows(old.len())
            .enumerate()
            .filter(|(_, w)| *w == old)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hits.len(), 1);
        let o = hits[0];
        let marker = tag.to_le_bytes();
        let s = (0..o)
            .rev()
            .find(|i| {
                r.get(*i..*i + 4) == Some(marker.as_slice()) && {
                    let l = u64::from_le_bytes(r[*i + 4..*i + 12].try_into().unwrap());
                    l < (r.len() as u64) && *i + 12 + l as usize >= o + old.len() + 4
                }
            })
            .unwrap();
        let n = u64::from_le_bytes(r[s + 4..s + 12].try_into().unwrap()) as usize - 4;
        r[o..o + new.len()].copy_from_slice(new);
        let crc = crc32(&[&r[s + 12..s + 12 + n]]);
        r[s + 12 + n..s + 16 + n].copy_from_slice(&crc.to_le_bytes());
        r
    }
    #[test]
    fn p2b_3dm_meta_refuses_dangling_group_material_or_block_ref() {
        let id = read_native_3dm(FILE).unwrap().metadata.blocks[0].id;
        let mut original = vec![0x10];
        original.extend_from_slice(&id);
        let mut other = original.clone();
        other[3] ^= 1;
        for broken in [
            mutate_leaf(FILE, &original, &other, CLASS_DATA),
            mutate_leaf(
                FILE,
                &[16, 1, 18, 1, 0, 0, 0, 0, 0, 0, 0, 0],
                &[16, 1, 18, 1, 0, 0, 0, 7, 0, 0, 0, 0],
                0x02008072,
            ),
            mutate_leaf(
                FILE,
                &[4, 0, 0, 0, 0, 16, 1, 18, 1],
                &[4, 7, 0, 0, 0, 16, 1, 18, 1],
                0x02008072,
            ),
        ] {
            assert!(matches!(
                read_native_3dm(&broken),
                Err(BrepV2Error::InvalidParameter { .. })
            ));
        }
    }
    #[test]
    fn p2b_3dm_meta_refuses_singular_transform_without_flattening() {
        let id = read_native_3dm(FILE).unwrap().metadata.blocks[0].id;
        let mut key = vec![0x10];
        key.extend_from_slice(&id);
        key.extend_from_slice(&1f64.to_le_bytes());
        let mut zero = key.clone();
        zero[17..].fill(0);
        let f = mutate_leaf(FILE, &key, &zero, CLASS_DATA);
        assert!(matches!(
            read_native_3dm(&f),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

#[cfg(test)]
mod metadata_graph_tests {
    use super::*;
    const FILE: &[u8] = include_bytes!("brep/v2/testdata/p2b_native_metadata.3dm");
    // A parent that contains a child-block occurrence is valid, but the same
    // relationship in reverse would make an infinite definition graph.
    #[test]
    fn p2b_3dm_meta_validates_nested_block_dependencies_without_recursion() {
        let mut f = read_native_3dm(FILE).unwrap();
        let bid = f.metadata.blocks[0].id;
        let mut parent = f.metadata.blocks[0].clone();
        parent.id = [88; 16];
        parent.index = 1;
        let oi = f
            .objects
            .iter()
            .position(|o| matches!(o.geometry, Native3dmGeometry::Instance(_)))
            .unwrap();
        f.objects[oi].attributes.mode = 3;
        parent.members = vec![f.objects[oi].id];
        f.metadata.blocks.push(parent.clone());
        let validate = |f: &Native3dmGeometryFile| {
            let mut ids = f
                .layers
                .iter()
                .map(|l| l.id)
                .chain(f.objects.iter().map(|o| o.id))
                .collect();
            document_metadata::validate(&f.metadata, &f.layers, &f.objects, &mut ids)
        };
        validate(&f).unwrap();
        let mut circular = f.objects[oi].clone();
        circular.id = [42; 16];
        let Native3dmGeometry::Instance(ref mut inst) = circular.geometry else {
            unreachable!()
        };
        inst.definition_id = parent.id;
        f.metadata
            .blocks
            .iter_mut()
            .find(|b| b.id == bid)
            .unwrap()
            .members
            .push(circular.id);
        f.objects.push(circular);
        assert!(matches!(
            validate(&f),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
}

#[cfg(test)]
#[path = "brep/v2/io_3dm_document_tests.rs"]
mod stage2_native_tests;

#[cfg(test)]
#[path = "io_3dm_v2/write_roundtrip_tests.rs"]
mod write_roundtrip_tests;
