//! Standard native engineering exchange witnesses for an immutable release.
//! The original managed profession archive remains authoritative. Every
//! generated payload is parsed by the independent native reader and its
//! admitted model is compared to the same pinned detached source scope.
//! This does not claim exchange formats encode native history/AI/brief state.
use crate::ifc4::{
    lint_ifc,
    workbench::{read_workbench_ifc, write_workbench_ifc},
    IfcSourceSchema, LintStatus,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tomo_geom::Vec3;
use tomo_nurbs::{
    brep::v2::{
        command::KernelEntityV2,
        measure::measure_with_tolerance,
        session::KernelSessionV2,
        session_document::{DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentOwnerV2},
        step_io::{read_workbench_step, write_workbench_step, StepSchema},
        validate::validate,
        workbench_exchange::export_scope,
        BrepBodyV2, ShellKind,
    },
    io_3dm_v2::{import_native_3dm_document_at, write_native_3dm_document, Native3dmWriteVersion},
};

const TOL_M: f64 = 1e-9;
const TOL_REL: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExchangeFormat {
    Ifc4,
    ThreeDmV8,
    StepAp242,
}
impl ExchangeFormat {
    pub const ALL: [Self; 3] = [Self::Ifc4, Self::ThreeDmV8, Self::StepAp242];
    pub fn extension(self) -> &'static str {
        match self {
            Self::Ifc4 => "ifc",
            Self::ThreeDmV8 => "3dm",
            Self::StepAp242 => "step",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopologyCounts {
    pub solids: usize,
    pub sheets: usize,
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    pub shells: usize,
    pub loops: usize,
    pub coedges: usize,
    pub curves: usize,
    pub points: usize,
}
impl Default for TopologyCounts {
    fn default() -> Self {
        Self {
            solids: 0,
            sheets: 0,
            vertices: 0,
            edges: 0,
            faces: 0,
            shells: 0,
            loops: 0,
            coedges: 0,
            curves: 0,
            points: 0,
        }
    }
}
impl TopologyCounts {
    fn body(&mut self, b: &BrepBodyV2) {
        if closed(b) {
            self.solids += 1
        } else {
            self.sheets += 1
        }
        self.vertices += b.vertices.len();
        self.edges += b.edges.len();
        self.faces += b.faces.len();
        self.shells += b.shells.len();
        self.loops += b.loops.len();
        self.coedges += b.coedges.len();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SolidWitness {
    pub object_id: String,
    pub name: String,
    pub source_native_id: String,
    pub cold_native_id: String,
    pub area_m2: f64,
    pub volume_m3: f64,
    pub bounds_m: [[f64; 3]; 2],
    pub centroid_m: [f64; 3],
    pub layer_id: String,
    pub layer_name: String,
    pub material_name: Option<String>,
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub shell_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExchangeSummary {
    pub format: ExchangeFormat,
    pub byte_length: u64,
    pub sha256: String,
    pub unit_system: u32,
    pub metres_per_unit: f64,
    pub source_topology: TopologyCounts,
    pub cold_topology: TopologyCounts,
    pub matched_objects: usize,
    pub source_layer_count: usize,
    pub cold_layer_count: usize,
    pub matched_used_layers: usize,
    pub matched_groups: usize,
    pub matched_material_assignments: usize,
    pub source_material_count: usize,
    pub cold_material_count: usize,
    pub independently_linted_ifc_products: Option<usize>,
    pub independently_linted_ifc_rows: Option<usize>,
    pub max_world_vertex_difference_m: f64,
    pub max_bounds_difference_m: f64,
    pub max_centroid_difference_m: f64,
    pub max_area_difference_m2: f64,
    pub max_volume_difference_m3: f64,
    pub per_solid: Vec<SolidWitness>,
    /// This is an admitted standard geometry/metadata witness, not a full
    /// native managed archive, BIM-source-authoring or history equivalence.
    pub limitations: Vec<String>,
}

#[derive(Debug)]
pub struct VerifiedExchange {
    pub format: ExchangeFormat,
    pub bytes: Vec<u8>,
    pub summary: ExchangeSummary,
}

fn invalid(reason: impl Into<String>) -> String {
    reason.into()
}
fn closed(b: &BrepBodyV2) -> bool {
    b.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && b.shells.iter().all(|s| s.kind != ShellKind::Open)
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn relative_eq(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= TOL_REL * a.abs().max(b.abs()).max(1.)
}
fn position_eq(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= TOL_M
}
fn close_position_pair(a: [f64; 3], b: [f64; 3], max: &mut f64) -> bool {
    let mut valid = true;
    for (a, b) in a.into_iter().zip(b) {
        *max = (*max).max((a - b).abs());
        valid &= position_eq(a, b);
    }
    valid
}
fn vertices(b: &BrepBodyV2) -> Result<Vec<[f64; 3]>, String> {
    let mut out = b
        .vertices
        .iter()
        .map(|v| {
            b.placement
                .world_point(v.position)
                .map(xyz)
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    out.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    Ok(out)
}
fn layer<'a>(g: &'a DocumentGraphV2, id: &DocumentIdV2) -> Result<&'a str, String> {
    g.layers
        .iter()
        .find(|l| &l.id == id)
        .map(|l| l.name.as_str())
        .ok_or_else(|| invalid("Native layer missing"))
}
fn material(session: &KernelSessionV2, id: &DocumentIdV2) -> Result<Option<String>, String> {
    let props = session
        .document_effective_properties(id, &[])
        .map_err(|e| e.to_string())?;
    props
        .material
        .map(|mid| {
            session
                .document_graph()
                .and_then(|g| g.materials.iter().find(|m| m.id == mid))
                .map(|m| m.name.clone())
                .ok_or_else(|| invalid("Native assigned material missing"))
        })
        .transpose()
}
fn group_map(
    g: &DocumentGraphV2,
    format: ExchangeFormat,
) -> BTreeMap<String, (String, Vec<String>)> {
    g.groups
        .iter()
        .filter(|group| format != ExchangeFormat::Ifc4 || !group.members.is_empty())
        .map(|group| {
            let mut members = group
                .members
                .iter()
                .map(|id| id.0.clone())
                .collect::<Vec<_>>();
            members.sort();
            (group.id.0.clone(), (group.name.clone(), members))
        })
        .collect()
}

/// Existing native scope adapter binds loose roots to real deterministic
/// object/layer identities, retains represented native geometry, and does
/// not write source history. It is not a rebuilt display or mesh document.
fn scope(source: &KernelSessionV2) -> Result<KernelSessionV2, String> {
    export_scope(source, None, None).map_err(|e| format!("Release exchange source: {e}"))
}
fn encode(scoped: &KernelSessionV2, format: ExchangeFormat) -> Result<Vec<u8>, String> {
    match format {
        ExchangeFormat::Ifc4 => write_workbench_ifc(scoped).map_err(|e| e.to_string()),
        ExchangeFormat::ThreeDmV8 => {
            write_native_3dm_document(scoped, Native3dmWriteVersion::V8).map_err(|e| e.to_string())
        }
        ExchangeFormat::StepAp242 => {
            write_workbench_step(scoped, StepSchema::Ap242).map_err(|e| e.to_string())
        }
    }
    .map_err(|e| {
        format!(
            "{} exchange cannot be represented natively: {e}",
            format.extension()
        )
    })
}

fn cold_read(
    format: ExchangeFormat,
    bytes: &[u8],
) -> Result<(KernelSessionV2, Option<(usize, usize)>), String> {
    let mut cold = KernelSessionV2::new("release-exchange-cold").map_err(|e| e.to_string())?;
    match format {
        ExchangeFormat::ThreeDmV8 => {
            let (native, _receipt) =
                import_native_3dm_document_at(bytes, &mut cold, 0).map_err(|e| e.to_string())?;
            if native.version != 80 {
                return Err(invalid("Expected strict Rhino 3DM V8 native archive"));
            }
            Ok((cold, None))
        }
        ExchangeFormat::StepAp242 => {
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            if !text.contains("FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'))") {
                return Err(invalid("Expected native AP242 STEP schema"));
            }
            let (g, e) = read_workbench_step(bytes).map_err(|e| e.to_string())?;
            cold.import_document_atomic_at(0, g, e)
                .map_err(|e| e.to_string())?;
            Ok((cold, None))
        }
        ExchangeFormat::Ifc4 => {
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            let lint = lint_ifc(text);
            if lint.schema != Some(IfcSourceSchema::Ifc4)
                || lint.status != LintStatus::Verified
                || !lint.issues.is_empty()
            {
                return Err(invalid(format!(
                    "Native IFC4 independent lint not verified: {:?} {:?}",
                    lint.status, lint.issues
                )));
            }
            let counts = (lint.products.len(), lint.rows);
            let (g, e) = read_workbench_ifc(bytes).map_err(|e| e.to_string())?;
            cold.import_document_atomic_at(0, g, e)
                .map_err(|e| e.to_string())?;
            Ok((cold, Some(counts)))
        }
    }
}

/// Read back the exact stored bytes, not the source checkpoint or a generated
/// receipt supplied by a caller. The caller also verifies the returned SHA
/// against the immutable release ledger prior to exposing a release.
fn verify_scoped(
    scoped: &KernelSessionV2,
    format: ExchangeFormat,
    bytes: &[u8],
    digest: impl Fn(&[u8]) -> String,
) -> Result<ExchangeSummary, String> {
    let (cold, lint) = cold_read(format, bytes)?;
    let g = scoped
        .document_graph()
        .ok_or_else(|| invalid("Missing exact source graph"))?;
    let h = cold
        .document_graph()
        .ok_or_else(|| invalid("Missing exact cold graph"))?;
    if g.unit_system != h.unit_system || g.metres_per_unit != h.metres_per_unit {
        return Err(invalid("Exchange length unit changed"));
    }
    if !g.instances.is_empty() || !g.definitions.is_empty() {
        // IFC/STEP standard document writers cannot certify linked assembly
        // preservation. Do not claim an exchange verified for such a release.
        return Err(invalid("Linked Block assembly exchange needs the native assembly profile; independent solid export cannot substitute"));
    }
    if g.objects.len() != h.objects.len() || scoped.entities().count() != cold.entities().count() {
        return Err(invalid("Exchange object or entity count changed"));
    }
    let groups = group_map(g, format);
    if groups != group_map(h, format) {
        return Err(invalid("Exchange group membership changed"));
    }
    let cold_objects = h
        .objects
        .iter()
        .map(|o| (&o.id, o))
        .collect::<BTreeMap<_, _>>();
    let mut limitations=vec![
        "Standard exchange bytes are independent geometry witnesses, not native Undo/Redo, source attachments, IFC assignment, task brief or meeting history archives".into(),
        "Object identity matched by stable exported document UUID; format-derived local topology identifiers are not native editing identity".into(),
        format!("World vertex/bounds/centroid tolerance {TOL_M} m; native area/volume relative tolerance {TOL_REL}, with unit floor"),
    ];
    if format == ExchangeFormat::Ifc4 {
        limitations.push("IFC4 workbench geometry uses generated IFC spatial container and building-element proxy classification; native IFC source semantics and original material properties remain in managed archive".into());
        limitations.push("IFC4 workbench verifies assigned material names and used layers; unused layer/material tables are not promised by workbench export".into());
        limitations.push("IFC4 lint covers its documented bounded native geometry and reference scope, not full EXPRESS validation".into());
    }
    if format == ExchangeFormat::StepAp242 {
        limitations.push(
            "Native STEP AP242 document writer does not transport native material assignments"
                .into(),
        );
    }
    let mut summary = ExchangeSummary {
        format,
        byte_length: bytes.len() as u64,
        sha256: digest(bytes),
        unit_system: g.unit_system,
        metres_per_unit: g.metres_per_unit,
        source_topology: TopologyCounts::default(),
        cold_topology: TopologyCounts::default(),
        matched_objects: 0,
        source_layer_count: g.layers.len(),
        cold_layer_count: h.layers.len(),
        matched_used_layers: 0,
        matched_groups: groups.len(),
        matched_material_assignments: 0,
        source_material_count: g.materials.len(),
        cold_material_count: h.materials.len(),
        independently_linted_ifc_products: lint.map(|v| v.0),
        independently_linted_ifc_rows: lint.map(|v| v.1),
        max_world_vertex_difference_m: 0.,
        max_bounds_difference_m: 0.,
        max_centroid_difference_m: 0.,
        max_area_difference_m2: 0.,
        max_volume_difference_m3: 0.,
        per_solid: vec![],
        limitations,
    };
    let mut used_layers = std::collections::BTreeSet::new();
    for o in &g.objects {
        let other = cold_objects
            .get(&o.id)
            .ok_or_else(|| invalid(format!("Missing stable exported object {}", o.id.0)))?;
        let (
            DocumentGeometryV2::SessionEntity { id },
            DocumentGeometryV2::SessionEntity { id: cold_id },
        ) = (&o.geometry, &other.geometry)
        else {
            return Err(invalid(
                "Unrepresented linked geometry in standard release exchange",
            ));
        };
        if o.owner != DocumentOwnerV2::Model || other.owner != DocumentOwnerV2::Model {
            return Err(invalid("Changed model object ownership"));
        }
        let expected_name = if format == ExchangeFormat::Ifc4 && o.name.trim().is_empty() {
            &id.0
        } else {
            &o.name
        };
        if other.name != *expected_name
            || o.layer != other.layer
            || layer(g, &o.layer)? != layer(h, &other.layer)?
        {
            return Err(invalid(format!(
                "Exchange object name/layer changed for {}",
                o.id.0
            )));
        }
        used_layers.insert(o.layer.clone());
        let source_material = material(scoped, &o.id)?;
        if format != ExchangeFormat::StepAp242 {
            if source_material != material(&cold, &other.id)? {
                return Err(invalid(format!(
                    "Exchange effective material name changed for {}",
                    o.id.0
                )));
            }
            if source_material.is_some() {
                summary.matched_material_assignments += 1;
            }
        }
        let first = scoped
            .entity(id)
            .ok_or_else(|| invalid("Missing source native entity"))?;
        let second = cold
            .entity(cold_id)
            .ok_or_else(|| invalid("Missing cold native entity"))?;
        match (first, second) {
            (KernelEntityV2::Body { body: a }, KernelEntityV2::Body { body: b }) => {
                validate(a, TOL_M).map_err(|e| e.to_string())?;
                validate(b, TOL_M).map_err(|e| e.to_string())?;
                let (mut ta, mut tb) = (TopologyCounts::default(), TopologyCounts::default());
                ta.body(a);
                tb.body(b);
                if ta != tb {
                    return Err(invalid(format!(
                        "Cold native body topology changed: {}",
                        o.id.0
                    )));
                }
                let (av, bv) = (vertices(a)?, vertices(b)?);
                for (va, vb) in av.into_iter().zip(bv) {
                    if !close_position_pair(va, vb, &mut summary.max_world_vertex_difference_m) {
                        return Err(invalid(format!(
                            "Cold native body world vertices changed: {}",
                            o.id.0
                        )));
                    }
                }
                if closed(a) {
                    let ma = measure_with_tolerance(a, TOL_M).map_err(|e| e.to_string())?;
                    let mb = measure_with_tolerance(b, TOL_M).map_err(|e| e.to_string())?;
                    if ma.volume <= 0.
                        || mb.volume <= 0.
                        || !relative_eq(ma.volume, mb.volume)
                        || !relative_eq(ma.area, mb.area)
                        || !close_position_pair(
                            xyz(ma.bounds.min),
                            xyz(mb.bounds.min),
                            &mut summary.max_bounds_difference_m,
                        )
                        || !close_position_pair(
                            xyz(ma.bounds.max),
                            xyz(mb.bounds.max),
                            &mut summary.max_bounds_difference_m,
                        )
                        || !close_position_pair(
                            xyz(ma.centroid),
                            xyz(mb.centroid),
                            &mut summary.max_centroid_difference_m,
                        )
                    {
                        return Err(invalid(format!(
                            "Cold native solid SI measures changed: {}",
                            o.id.0
                        )));
                    }
                    summary.max_area_difference_m2 = summary
                        .max_area_difference_m2
                        .max((ma.area - mb.area).abs());
                    summary.max_volume_difference_m3 = summary
                        .max_volume_difference_m3
                        .max((ma.volume - mb.volume).abs());
                    summary.per_solid.push(SolidWitness {
                        object_id: o.id.0.clone(),
                        name: other.name.clone(),
                        source_native_id: id.0.clone(),
                        cold_native_id: cold_id.0.clone(),
                        area_m2: mb.area,
                        volume_m3: mb.volume,
                        bounds_m: [xyz(mb.bounds.min), xyz(mb.bounds.max)],
                        centroid_m: xyz(mb.centroid),
                        layer_id: o.layer.0.clone(),
                        layer_name: layer(g, &o.layer)?.into(),
                        material_name: if format == ExchangeFormat::StepAp242 {
                            None
                        } else {
                            source_material
                        },
                        vertex_count: b.vertices.len(),
                        edge_count: b.edges.len(),
                        face_count: b.faces.len(),
                        shell_count: b.shells.len(),
                    });
                } else {
                    // Open geometry lacks signed solid moments. Equality of
                    // complete native B-Rep after remapping only owner ID is
                    // required, not a vertices-only assertion of sheet equality.
                    let mut normalized = b.clone();
                    normalized.id = a.id.clone();
                    if &normalized != a {
                        return Err(invalid(format!(
                            "Cold open sheet native representation differs: {}",
                            o.id.0
                        )));
                    }
                }
                summary.source_topology.body(a);
                summary.cold_topology.body(b);
            }
            (KernelEntityV2::Curve { curve: a, .. }, KernelEntityV2::Curve { curve: b, .. })
                if a == b =>
            {
                summary.source_topology.curves += 1;
                summary.cold_topology.curves += 1;
            }
            (KernelEntityV2::Point { point: a, .. }, KernelEntityV2::Point { point: b, .. })
                if a == b =>
            {
                summary.source_topology.points += 1;
                summary.cold_topology.points += 1;
            }
            _ => {
                return Err(invalid(format!(
                    "Cold native geometry kind or exact curve/point changed: {}",
                    o.id.0
                )))
            }
        }
        summary.matched_objects += 1;
    }
    if format != ExchangeFormat::Ifc4 {
        let table = |g: &DocumentGraphV2| {
            g.layers
                .iter()
                .map(|l| (l.id.0.clone(), l.name.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        if table(g) != table(h) {
            return Err(invalid("Cold layer table changed"));
        }
    }
    if format == ExchangeFormat::ThreeDmV8 {
        let table = |g: &DocumentGraphV2| {
            g.materials
                .iter()
                .map(|m| (m.id.0.clone(), m.name.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        if table(g) != table(h) {
            return Err(invalid("Cold 3DM material table changed"));
        }
    }
    summary.matched_used_layers = used_layers.len();
    summary
        .per_solid
        .sort_by(|a, b| a.object_id.cmp(&b.object_id));
    Ok(summary)
}

/// Generate all three native exchange payloads and independently cold verify.
/// The caller may stage completed outputs only after the entire call succeeds.
pub fn generate_release_exchange(
    source: &KernelSessionV2,
    digest: impl Fn(&[u8]) -> String + Copy,
) -> Result<Vec<VerifiedExchange>, String> {
    let scoped = scope(source)?;
    let mut out = Vec::with_capacity(3);
    for format in ExchangeFormat::ALL {
        let bytes = encode(&scoped, format)?;
        let summary = verify_scoped(&scoped, format, &bytes, digest)?;
        out.push(VerifiedExchange {
            format,
            bytes,
            summary,
        });
    }
    Ok(out)
}
/// Cold verify an immutable payload read from release storage. Require the
/// cold summary and SHA to equal the signed ledger summary.
pub fn verify_release_exchange(
    source: &KernelSessionV2,
    format: ExchangeFormat,
    bytes: &[u8],
    digest: impl Fn(&[u8]) -> String,
) -> Result<ExchangeSummary, String> {
    let scoped = scope(source)?;
    verify_scoped(&scoped, format, bytes, digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, RigidPlacement};
    // Geometry-only test callback; actual CLI/Tauri release tests use SHA-256.
    // We do not assert cryptographic behavior of this injected fixture digest.
    fn test_digest(bytes: &[u8]) -> String {
        format!("{:064x}", bytes.len())
    }
    fn model() -> KernelSessionV2 {
        let mut s = KernelSessionV2::new("release-test").unwrap();
        let bodies = (0..2)
            .map(|i| {
                create_box(
                    BodyId(format!("box-{i}")),
                    RigidPlacement::try_from(Plane {
                        origin: Vec3::new(4. * f64::from(i), 0., 0.),
                        ..Plane::xy()
                    })
                    .unwrap(),
                    1.,
                    2.,
                    3.,
                )
                .unwrap()
            })
            .collect();
        s.import_bodies_atomic_at(0, bodies).unwrap();
        s
    }
    #[test]
    fn layered_named_material_and_group_witnesses() {
        use tomo_nurbs::brep::v2::session_document::{
            DocumentGroupV2, DocumentMaterialSourceV2, DocumentMaterialV2,
        };
        let raw = model();
        let scoped = scope(&raw).unwrap();
        let mut graph = scoped.document_graph().unwrap().clone();
        graph.layers[0].name = "Structural frame".into();
        let mid = DocumentIdV2("5f0c5238-1194-4000-8000-000000000001".into());
        let groupid = DocumentIdV2("5f0c5238-1194-4000-8000-000000000002".into());
        graph.materials.push(DocumentMaterialV2 {
            id: mid.clone(),
            name: "Concrete".into(),
            face_bindings: vec![],
            plugin_id: None,
            ambient: [0; 4],
            diffuse: [128, 128, 128, 0],
            emission: [0; 4],
            specular: [0; 4],
            reflection: [0; 4],
            transparent: [0; 4],
            ior: 1.,
            reflectivity: 0.,
            shine: 0.,
            transparency: 0.,
            shareable: true,
            disable_lighting: false,
            fresnel: false,
            reflection_glossiness: 0.,
            refraction_glossiness: 0.,
            fresnel_ior: 1.,
            render_material_id: None,
            use_texture_alpha: false,
        });
        for (i, o) in graph.objects.iter_mut().enumerate() {
            o.name = format!("Structural member {i}");
            o.material = Some(mid.clone());
            o.material_source = DocumentMaterialSourceV2::Object;
        }
        graph.groups.push(DocumentGroupV2 {
            id: groupid,
            name: "Frame group".into(),
            members: graph.objects.iter().map(|o| o.id.clone()).collect(),
        });
        let mut s = KernelSessionV2::new("release-material-test").unwrap();
        s.import_document_atomic_at(
            0,
            graph,
            scoped.entities().map(|(_, e)| e.clone()).collect(),
        )
        .unwrap();
        let files = generate_release_exchange(&s, test_digest).unwrap();
        for file in files {
            assert_eq!(file.summary.matched_groups, 1);
            assert_eq!(file.summary.matched_used_layers, 1);
            assert!(file
                .summary
                .per_solid
                .iter()
                .all(|b| b.layer_name == "Structural frame"));
            if file.format == ExchangeFormat::StepAp242 {
                assert_eq!(file.summary.matched_material_assignments, 0);
            } else {
                assert_eq!(file.summary.matched_material_assignments, 2);
                assert!(file
                    .summary
                    .per_solid
                    .iter()
                    .all(|b| b.material_name.as_deref() == Some("Concrete")));
            }
        }
    }

    #[test]
    fn real_standard_three_format_cold_release_geometry() {
        let source = model();
        let original = source.export_checkpoint_json().unwrap();
        let files = generate_release_exchange(&source, test_digest).unwrap();
        assert_eq!(files.len(), 3);
        let expected_objects = files[0]
            .summary
            .per_solid
            .iter()
            .map(|body| body.object_id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        for file in files {
            assert_eq!(
                file.summary
                    .per_solid
                    .iter()
                    .map(|body| body.source_native_id.as_str())
                    .collect::<std::collections::BTreeSet<_>>(),
                std::collections::BTreeSet::from(["box-0", "box-1"])
            );
            assert_eq!(
                file.summary
                    .per_solid
                    .iter()
                    .map(|body| body.object_id.clone())
                    .collect::<std::collections::BTreeSet<_>>(),
                expected_objects
            );
            assert!(file
                .summary
                .per_solid
                .iter()
                .all(|body| !body.cold_native_id.is_empty()));
            assert_eq!(file.summary.matched_objects, 2);
            assert_eq!(file.summary.source_topology, file.summary.cold_topology);
            assert_eq!(file.summary.cold_topology.solids, 2);
            assert_eq!(file.summary.cold_topology.faces, 12);
            assert!(file
                .summary
                .per_solid
                .iter()
                .all(|b| (b.volume_m3 - 6.).abs() < 1e-9));
            assert_eq!(
                file.summary,
                verify_release_exchange(&source, file.format, &file.bytes, test_digest).unwrap()
            );
        }
        assert_eq!(source.export_checkpoint_json().unwrap(), original);
    }
    #[test]
    fn wrong_native_payload_is_not_a_valid_geometry_witness() {
        let source = model();
        for format in ExchangeFormat::ALL {
            assert!(verify_release_exchange(
                &source,
                format,
                b"not a standard native exchange payload",
                test_digest
            )
            .is_err());
        }
    }
}
