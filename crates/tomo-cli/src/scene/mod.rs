//! Scene document, JSON/blueprint loading, geometry commands and export.
//!
//! A [`SceneDoc`] is the CLI/MCP interchange format: a versioned list of
//! triangle meshes and sampled curves serialised as plain JSON. Blueprint
//! graphs can be evaluated into a `SceneDoc`, and native CAD files
//! (STEP/OBJ/IGES and other supported formats) can be imported into one.

mod boolean_split;
mod commands;
mod export;
mod extrusion;
mod kernel;
pub(crate) use kernel::run_kernel;

pub use export::{
    apply_param_overrides, convert_file, doc_from_json_value_with_params,
    eval_blueprint_graph, inspect_path_with_sections, inspect_with_preview, load_any, load_blueprint,
    parse_section_heights,
};

use std::collections::BTreeMap;
use std::path::Path;

use tomo_geom::{mesh_volume_and_area, BoundingBox, Curve, TriMesh, Vec3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Value};

pub type CliResult<T> = Result<T, String>;

fn default_version() -> String {
    "1.0".to_string()
}

fn default_subd_smooth() -> bool {
    true
}

// Serde mirror of `tomo_nurbs::BrepSolid`: the NURBS crate derives
// `Serialize`/`Deserialize` on its surfaces and curves but not on the
// B-Rep wrappers, so `SceneDoc` (which) derives both traits serialises
// solids through these plain-data stand-ins. JSON written before these
// fields existed still loads: every new field defaults to empty/`true`.
#[derive(Serialize, Deserialize)]
struct BrepEdgeRepr {
    curve: tomo_nurbs::NurbsCurve,
    reversed: bool,
}

#[derive(Serialize, Deserialize)]
struct TrimLoopRepr {
    edges: Vec<BrepEdgeRepr>,
    closed: bool,
}

#[derive(Serialize, Deserialize)]
struct BrepFaceRepr {
    surface: tomo_nurbs::NurbsSurface,
    loops: Vec<TrimLoopRepr>,
    reversed: bool,
}

#[derive(Serialize, Deserialize)]
struct BrepSolidRepr {
    name: String,
    faces: Vec<BrepFaceRepr>,
    closed: bool,
}

fn brep_solid_repr(solid: &tomo_nurbs::BrepSolid) -> BrepSolidRepr {
    BrepSolidRepr {
        name: solid.name.clone(),
        closed: solid.closed,
        faces: solid
            .faces
            .iter()
            .map(|face| BrepFaceRepr {
                surface: face.surface.clone(),
                reversed: face.reversed,
                loops: face
                    .loops
                    .iter()
                    .map(|trim| TrimLoopRepr {
                        closed: trim.closed,
                        edges: trim
                            .edges
                            .iter()
                            .map(|edge| BrepEdgeRepr {
                                curve: edge.curve.clone(),
                                reversed: edge.reversed,
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn brep_solid_from_repr(repr: BrepSolidRepr) -> tomo_nurbs::BrepSolid {
    tomo_nurbs::BrepSolid {
        name: repr.name,
        closed: repr.closed,
        faces: repr
            .faces
            .into_iter()
            .map(|face| tomo_nurbs::BrepFace {
                surface: face.surface,
                reversed: face.reversed,
                uv_loops: Vec::new(),
                loops: face
                    .loops
                    .into_iter()
                    .map(|trim| tomo_nurbs::TrimLoop {
                        closed: trim.closed,
                        edges: trim
                            .edges
                            .into_iter()
                            .map(|edge| tomo_nurbs::BrepEdge {
                                curve: edge.curve,
                                reversed: edge.reversed,
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn serialize_nurbs_solids<S>(
    solids: &Vec<tomo_nurbs::BrepSolid>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let reprs: Vec<BrepSolidRepr> = solids.iter().map(brep_solid_repr).collect();
    reprs.serialize(serializer)
}

fn deserialize_nurbs_solids<'de, D>(
    deserializer: D,
) -> Result<Vec<tomo_nurbs::BrepSolid>, D::Error>
where
    D: Deserializer<'de>,
{
    let reprs = Vec::<BrepSolidRepr>::deserialize(deserializer)?;
    Ok(reprs.into_iter().map(brep_solid_from_repr).collect())
}

fn nurbs_solids_equal(
    a: &[tomo_nurbs::BrepSolid],
    b: &[tomo_nurbs::BrepSolid],
) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.name == y.name
                && x.closed == y.closed
                && x.faces.len() == y.faces.len()
                && x.faces.iter().zip(&y.faces).all(|(f, g)| {
                    f.reversed == g.reversed
                        && f.surface == g.surface
                        && f.loops.len() == g.loops.len()
                        && f.loops.iter().zip(&g.loops).all(|(l, m)| {
                            l.closed == m.closed
                                && l.edges.len() == m.edges.len()
                                && l.edges.iter().zip(&m.edges).all(|(e, h)| {
                                    e.reversed == h.reversed && e.curve == h.curve
                                })
                        })
                })
        })
}

/// Construction plane: an origin plus a (stored unit) normal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CPlane {
    pub origin: Vec3,
    pub normal: Vec3,
}

impl Default for CPlane {
    fn default() -> Self {
        Self {
            origin: Vec3::zero(),
            normal: Vec3::unit_z(),
        }
    }
}

impl CPlane {
    /// World Top plane, the default.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn default_visible() -> bool {
    true
}

/// Display state of a named layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerState {
    pub name: String,
    #[serde(default = "default_visible")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

impl LayerState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visible: true,
            locked: false,
            color: None,
        }
    }
}

/// A named object collection stored for later `Insert`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockDef {
    pub name: String,
    #[serde(default)]
    pub meshes: Vec<TriMesh>,
    #[serde(default)]
    pub curves: Vec<Curve>,
}

/// One placed instance of a block definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockInstance {
    /// Block definition name.
    pub name: String,
    /// Object references belonging to this instance.
    #[serde(default)]
    pub members: Vec<String>,
}

/// A versioned scene: the meshes and curves produced by a blueprint graph,
/// the `cmd` command language, or a CAD import.
///
/// Alongside the tessellated display meshes/curves, primitive commands
/// also store exact `tomo-nurbs` B-Rep solids/curves (used for
/// true NURBS STEP export) and `tomo-subd` control cages. All new
/// fields are serde-defaulted, so pre-existing scene JSON loads
/// unchanged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneDoc {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub meshes: Vec<TriMesh>,
    #[serde(default)]
    pub curves: Vec<Curve>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "serialize_nurbs_solids",
        deserialize_with = "deserialize_nurbs_solids"
    )]
    pub nurbs_solids: Vec<tomo_nurbs::BrepSolid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nurbs_curves: Vec<tomo_nurbs::NurbsCurve>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subd_meshes: Vec<tomo_subd::SubDMesh>,
    #[serde(default = "default_subd_smooth")]
    pub subd_smooth: bool,
    /// Object references selected by `SelAll`/`SelCrv`/`SelLayer`/`SelName`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selection: Vec<String>,
    /// Named groups: group name -> member object references.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub groups: BTreeMap<String, Vec<String>>,
    /// Block definitions created by `Block`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, BlockDef>,
    /// Block instances placed by `Insert`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_instances: Vec<BlockInstance>,
    /// Explicit layer table entries (layers also exist implicitly via
    /// each object's `layer` string).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerState>,
    /// Object references hidden by `Hide`/`Isolate`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// Object references locked by `Lock`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    /// Active construction plane.
    #[serde(default, skip_serializing_if = "CPlane::is_default")]
    pub cplane: CPlane,
}

impl PartialEq for SceneDoc {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
            && self.meshes == other.meshes
            && self.curves == other.curves
            && nurbs_solids_equal(&self.nurbs_solids, &other.nurbs_solids)
            && self.nurbs_curves == other.nurbs_curves
            && self.subd_meshes == other.subd_meshes
            && self.subd_smooth == other.subd_smooth
            && self.selection == other.selection
            && self.groups == other.groups
            && self.blocks == other.blocks
            && self.block_instances == other.block_instances
            && self.layers == other.layers
            && self.hidden == other.hidden
            && self.locked == other.locked
            && self.cplane == other.cplane
    }
}

impl Default for SceneDoc {
    fn default() -> Self {
        Self {
            version: default_version(),
            meshes: Vec::new(),
            curves: Vec::new(),
            nurbs_solids: Vec::new(),
            nurbs_curves: Vec::new(),
            subd_meshes: Vec::new(),
            subd_smooth: true,
            selection: Vec::new(),
            groups: BTreeMap::new(),
            blocks: BTreeMap::new(),
            block_instances: Vec::new(),
            layers: Vec::new(),
            hidden: Vec::new(),
            locked: Vec::new(),
            cplane: CPlane::default(),
        }
    }
}

impl SceneDoc {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_parts(meshes: Vec<TriMesh>, curves: Vec<Curve>) -> Self {
        Self {
            meshes,
            curves,
            ..Self::default()
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.meshes.iter().map(|m| m.vertex_count()).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|m| m.triangle_count()).sum()
    }

    pub fn bounding_box(&self) -> Option<BoundingBox> {
        let mut bbox = BoundingBox::empty();
        for mesh in &self.meshes {
            bbox.merge(&mesh.bounding_box());
        }
        for curve in &self.curves {
            bbox.merge(&curve.bounding_box());
        }
        if bbox.is_valid() {
            Some(bbox)
        } else {
            None
        }
    }

    pub fn volume(&self) -> f64 {
        self.meshes
            .iter()
            .map(|m| mesh_volume_and_area(m).0.abs())
            .sum()
    }

    pub fn surface_area(&self) -> f64 {
        self.meshes
            .iter()
            .map(|m| mesh_volume_and_area(m).1)
            .sum()
    }

    /// Total number of B-Rep faces across all exact NURBS solids.
    pub fn nurbs_face_count(&self) -> usize {
        self.nurbs_solids
            .iter()
            .map(|solid| solid.faces.len())
            .sum()
    }

    /// Number of trimmed B-Rep faces: faces carrying exact UV trim
    /// polygons or more than one loop (i.e. inner hole loops).
    pub fn trimmed_face_count(&self) -> usize {
        self.nurbs_solids
            .iter()
            .flat_map(|solid| solid.faces.iter())
            .filter(|face| !face.uv_loops.is_empty() || face.loops.len() > 1)
            .count()
    }

    /// STEP export flavour: `"nurbs_brep"` when exact NURBS solids or
    /// curves are present (true B-spline STEP export), else
    /// `"faceted_mesh"`.
    pub fn step_mode(&self) -> &'static str {
        if !self.nurbs_solids.is_empty() || !self.nurbs_curves.is_empty() {
            "nurbs_brep"
        } else {
            "faceted_mesh"
        }
    }

    /// Structured summary used by every CLI/MCP output flavour.
    pub fn summary(&self) -> Value {
        let volume = self.volume();
        let surface_area = self.surface_area();
        json!({
            "ok": true,
            "version": self.version,
            "mesh_count": self.meshes.len(),
            "meshes": self.meshes.len(),
            "curve_count": self.curves.len(),
            "curves": self.curves.len(),
            "nurbs_solid_count": self.nurbs_solids.len(),
            "nurbs_face_count": self.nurbs_face_count(),
            "trimmed_face_count": self.trimmed_face_count(),
            "nurbs_curve_count": self.nurbs_curves.len(),
            "step_mode": self.step_mode(),
            "subd_count": self.subd_meshes.len(),
            "object_count": self.meshes.len() + self.curves.len(),
            "vertex_count": self.vertex_count(),
            "vertices": self.vertex_count(),
            "triangle_count": self.triangle_count(),
            "triangles": self.triangle_count(),
            "bbox": self.bounding_box().as_ref().map(bbox_value),
            "volume": volume,
            "surface_area": surface_area,
            "area": surface_area,
            "selection_count": self.selection.len(),
            "hidden_count": self.hidden.len(),
            "locked_count": self.locked.len(),
            "group_count": self.groups.len(),
            "block_count": self.blocks.len(),
            "block_instance_count": self.block_instances.len(),
            "layer_count": self.layers.len(),
        })
    }

    /// Load a scene document (`--doc`); JSON only, by design.
    pub fn load(path: &Path) -> CliResult<Self> {
        load_scene_json(path)
    }

    pub fn save(&self, path: &Path) -> CliResult<()> {
        ensure_parent(path)?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| format!("failed to serialise scene {}: {e}", path.display()))?;
        std::fs::write(path, text)
            .map_err(|e| format!("failed to write scene {}: {e}", path.display()))
    }
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn ensure_parent(path: &Path) -> CliResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create directory {}: {e}", parent.display())
            })?;
        }
    }
    Ok(())
}

pub fn bbox_value(bbox: &BoundingBox) -> Value {
    if !bbox.is_valid() {
        return Value::Null;
    }
    json!({
        "min": vec3_json(bbox.min),
        "max": vec3_json(bbox.max),
        "center": vec3_json(bbox.center()),
        "size": vec3_json(bbox.size()),
    })
}

pub fn vec3_json(v: Vec3) -> Value {
    json!([v.x, v.y, v.z])
}

// This is a read-route classifier, not a Desktop project reader. Markers
// take precedence even when the remaining keys look like a native scene or
// blueprint. Never let serde defaults manufacture an empty alternate scene.
const SCENE_DATA_FIELDS: &[&str] = &[
    "meshes",
    "curves",
    "nurbs_solids",
    "nurbs_curves",
    "subd_meshes",
    "subd_smooth",
    "selection",
    "groups",
    "blocks",
    "block_instances",
    "layers",
    "hidden",
    "locked",
    "cplane",
];
const BLUEPRINT_FIELDS: &[&str] = &["graph", "blueprint", "nodes", "wires"];

fn preflight_json_envelope(value: &Value) -> CliResult<&serde_json::Map<String, Value>> {
    let object = value
        .as_object()
        .ok_or_else(|| "Expected a JSON object for a CLI scene or blueprint.".to_string())?;
    if object.get("schema").and_then(Value::as_str).is_some_and(|schema| {
        schema.starts_with("tomo.session-history/") || schema.starts_with("tomo.brep/")
    }) {
        return Err("Exact V2 input cannot be loaded as a legacy CLI SceneDoc; choose an explicit exact command.".to_string());
    }
    let desktop_app = object
        .get("app")
        .and_then(Value::as_str)
        .is_some_and(|app| ["TOMO3D", "OpenRhino-RS", "OpenRhino"]
            .iter()
            .any(|tag| tag.eq_ignore_ascii_case(app)));
    if desktop_app
        || [
            "schemaVersion",
            "exactBodies",
            "canonicalBodies",
            "cadLineReferences",
            "sketchRectangleOwners",
            "ownedRectangleStyles",
            "cadImportEvidence",
        ]
        .iter()
        .any(|key| object.contains_key(*key))
    {
        return Err("Desktop project JSON is not a CLI SceneDoc or native blueprint. Open it in Desktop or export an explicitly supported format.".to_string());
    }
    // Native CLI scenes and blueprints do not use an application format tag.
    // Reserve it and the known untagged hybrid authorities fail-closed.
    if object.contains_key("format")
        || object.contains_key("payload")
        || (object.contains_key("content") && object.contains_key("owners"))
        || (object.contains_key("document") && object.contains_key("owners"))
    {
        return Err("Unsupported JSON project format. Expected a native CLI SceneDoc or blueprint.".to_string());
    }
    let has_graph = BLUEPRINT_FIELDS.iter().any(|key| object.contains_key(*key));
    if has_graph
        && SCENE_DATA_FIELDS
            .iter()
            .any(|key| object.contains_key(*key))
    {
        return Err("Ambiguous JSON contains both CLI scene and blueprint fields.".to_string());
    }
    Ok(object)
}

fn preflight_scene_doc(value: &Value) -> CliResult<()> {
    let object = preflight_json_envelope(value)?;
    if BLUEPRINT_FIELDS.iter().any(|key| object.contains_key(*key)) {
        return Err(
            "Blueprint JSON is not a native CLI SceneDoc for this option.".to_string()
        );
    }
    let version_only = object.len() == 1 && object.contains_key("version");
    if !object.is_empty()
        && !version_only
        && !SCENE_DATA_FIELDS
            .iter()
            .any(|key| object.contains_key(*key))
    {
        return Err("Unrecognized CLI scene JSON fields.".to_string());
    }
    if object
        .get("version")
        .is_some_and(|version| version.as_str() != Some("1.0"))
    {
        return Err("Unsupported native CLI SceneDoc version; expected 1.0.".to_string());
    }
    Ok(())
}

pub fn load_scene_json(path: &Path) -> CliResult<SceneDoc> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let invalid = |error: serde_json::Error|
        format!("failed to parse scene JSON {}: {error}", path.display());
    let value: Value = serde_json::from_str(&text).map_err(invalid)?;
    preflight_scene_doc(&value)?;
    // Keep the existing typed deserializer on raw input; known-field duplicate
    // checks and native serde defaults still apply.
    serde_json::from_str(&text).map_err(invalid)
}

#[cfg(test)]
mod tests {
    use super::export::{doc_from_json_value, inspect_path};
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_path(name: &str, extension: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "tomo_cli_scene_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {actual} ~= {expected}"
        );
    }

    #[test]
    fn pushpull_point_contact_rejects_extend_without_writing() {
        let mut doc = SceneDoc::default();
        let mut mesh = TriMesh::new("Touching triangles");
        mesh.positions = vec![
            [0., 0., 0.], [1., 0., 0.], [1., 1., 0.],
            [1., 1., 0.], [2., 1., 0.], [2., 2., 0.],
        ];
        mesh.indices = vec![0, 1, 2, 3, 4, 5];
        doc.meshes.push(mesh);
        let before = serde_json::to_value(&doc.meshes).unwrap();
        let err = doc.apply_command("PushPull 0 1 extend").unwrap_err();
        assert!(err.contains("point contact"), "{err}");
        assert_eq!(serde_json::to_value(&doc.meshes).unwrap(), before);
        doc.apply_command("PushPull 0 1 extrude").unwrap();
        let result = &doc.meshes[0];
        assert_eq!(result.triangle_count(), 8);
        assert!(result.positions.iter().all(|p| p[0] <= 1. || p[2] == 0.));
    }

    #[test]
    fn inset_named_ratio_targets_the_requested_box_face() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 3 2").unwrap();
        let original = serde_json::to_value(&doc).unwrap();
        doc.apply_command("Inset 2 0.25").unwrap();
        let top = serde_json::to_value(&doc).unwrap();
        assert_ne!(original, top);
        assert_eq!(doc.meshes[0].triangle_count(), 20);
        approx(doc.volume(), 24.);
        let positions = &doc.meshes[0].positions;
        assert!(positions.contains(&[-1.5, -1.125, 1.]));
        assert!(!positions.contains(&[-1.5, -1.125, -1.]));
        for cmd in [
            "Inset 2 Ratio=0.25", "Inset face=2 25", "Inset Face=2 Ratio=25",
            "Inset Tri=2 Ratio=25", "Inset triangle_index=2 0.25",
        ] {
            let mut next: SceneDoc = serde_json::from_value(original.clone()).unwrap();
            next.apply_command(cmd).unwrap();
            assert_eq!(next.meshes[0].positions, doc.meshes[0].positions, "{cmd}");
        }
    }

    #[test]
    fn inset_bad_selection_preserves_the_entire_scene() {
        for cmd in [
            "Inset 999 Ratio=0.25", "Inset face=999 0.25", "Inset 2.5 0.25",
            "Inset 2 0", "Inset 2 95", "Inset face=NaN 0.25", "Inset -1 25",
            "Inset face=999 face=2 ratio=.25", "Inset tri=2 face=0 ratio=.25",
        ] {
            let mut doc = SceneDoc::default();
            doc.apply_command("Box 4 3 2").unwrap();
            let before = serde_json::to_value(&doc).unwrap();
            assert!(doc.apply_command(cmd).is_err(), "{cmd}");
            assert_eq!(serde_json::to_value(&doc).unwrap(), before);
        }
    }

    #[test]
    fn inset_uses_only_the_last_mesh_and_preserves_the_single_ratio_form() {
        let mut doc = SceneDoc::default();
        assert!(doc.apply_command("Inset 2 25").is_err());
        doc.apply_command("Box 4 3 2").unwrap();
        let mut control = doc.clone();
        control.apply_command("Inset 0 0.25").unwrap();
        let mut implicit = doc.clone();
        implicit.apply_command("Inset 25").unwrap();
        assert_eq!(implicit.meshes[0].positions, control.meshes[0].positions);
        doc.apply_command("Plane 2 2").unwrap();
        assert_eq!(doc.meshes[1].triangle_count(), 2);
        let before = serde_json::to_value(&doc).unwrap();
        assert!(doc.apply_command("Inset 2 25").is_err());
        assert_eq!(serde_json::to_value(&doc).unwrap(), before);
    }

    #[test]
    fn box_move_pushpull_what_volume() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 10 10 10").unwrap();
        approx(doc.volume(), 1000.0);

        doc.apply_command("Move 1,2,3").unwrap();
        let bbox = doc.bounding_box().expect("bbox after move");
        approx(bbox.min.x, -4.0);
        approx(bbox.min.y, -3.0);
        approx(bbox.max.z, 8.0);

        // Triangle 2 is on the top face of `make_box`.
        let info = doc.apply_command("PushPull 2 5 extrude").unwrap();
        approx(doc.volume(), 1500.0);

        let what = doc.apply_command("What").unwrap();
        approx(what["volume"].as_f64().unwrap(), 1500.0);
        assert_eq!(what["mesh_count"], json!(1));
        assert_eq!(info["mesh_count"], json!(1));
    }

    #[test]
    fn curve_extrude_pipe_and_transforms() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 2").unwrap();
        assert_eq!(doc.curves.len(), 1);
        doc.apply_command("ExtrudeCrv 3").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx(doc.volume(), 24.0);

        doc.apply_command("Clear").unwrap();
        assert!(doc.meshes.is_empty() && doc.curves.is_empty());

        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("Pipe 0.5").unwrap();
        let pipe_vol = doc.volume();
        let analytic_vol = std::f64::consts::PI * 0.25 * 10.0;
        assert!(
            (pipe_vol - analytic_vol).abs() / analytic_vol < 0.06,
            "pipe volume {pipe_vol} too far from analytic {analytic_vol}"
        );

        doc.apply_command("Scale 2").unwrap();
        approx(doc.volume(), pipe_vol * 8.0);
    }

    #[test]
    fn rotate_and_mirror_last_mesh() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 10 2 2").unwrap();
        doc.apply_command("Rotate 90").unwrap();
        let bbox = doc.bounding_box().unwrap();
        approx(bbox.size().x, 2.0);
        approx(bbox.size().y, 10.0);

        doc.apply_command("Mirror x").unwrap();
        approx(doc.volume(), 40.0);
    }

    #[test]
    fn scene_json_round_trip_and_exports() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 3 4").unwrap();
        doc.apply_command("Circle 1").unwrap();

        let json_path = temp_path("roundtrip", "json");
        doc.save(&json_path).unwrap();
        let loaded = SceneDoc::load(&json_path).unwrap();
        assert_eq!(loaded.meshes.len(), 1);
        assert_eq!(loaded.curves.len(), 1);
        approx(loaded.volume(), 24.0);
        let _ = std::fs::remove_file(&json_path);

        let step_path = temp_path("roundtrip", "step");
        doc.export_to(&step_path).unwrap();
        let text = std::fs::read_to_string(&step_path).unwrap();
        assert!(text.contains("ISO-10303"));
        let imported = load_any(&step_path, None).unwrap();
        assert_eq!(imported.meshes.len(), 1);
        approx(imported.volume(), 24.0);
        let _ = std::fs::remove_file(&step_path);

        let stl_path = temp_path("roundtrip", "stl");
        doc.export_to(&stl_path).unwrap();
        let stl_bytes = std::fs::read(&stl_path).unwrap();
        assert_eq!(stl_bytes.len(), 84 + 12 * 50);
        assert_eq!(
            u32::from_le_bytes([stl_bytes[80], stl_bytes[81], stl_bytes[82], stl_bytes[83]]),
            12
        );
        let imported = load_any(&stl_path, None).unwrap();
        assert_eq!(imported.meshes.len(), 1);
        approx(imported.volume(), 24.0);
        let _ = std::fs::remove_file(&stl_path);
    }

    #[test]
    fn blueprint_json_value_evaluates() {
        let value: Value = serde_json::from_str(
            r#"{
              "version": "1.0", "name": "t", "description": "",
              "nodes": [
                {"id":"box","kind":"solid.box","position":[0,0],
                 "params":{"width":{"kind":"Float","value":2.0},
                           "depth":{"kind":"Float","value":3.0},
                           "height":{"kind":"Float","value":4.0}},
                 "label":null},
                {"id":"vp","kind":"output.viewport","position":[0,0],
                 "params":{"name":{"kind":"String","value":"B"}},"label":null}
              ],
              "wires": [
                {"id":"w","from_node":"box","from_pin":"geometry",
                 "to_node":"vp","to_pin":"geometry"}
              ]
            }"#,
        )
        .unwrap();
        let doc = doc_from_json_value(&value).unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx(doc.volume(), 24.0);
    }

    #[test]
    fn inspect_and_convert_round_trip() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        let obj_path = temp_path("inspect", "obj");
        doc.export_to(&obj_path).unwrap();

        let info = inspect_path(&obj_path, None).unwrap();
        assert_eq!(info["mesh_count"], json!(1));
        assert_eq!(info["triangle_count"], json!(12));
        approx(info["volume"].as_f64().unwrap(), 8.0);
        assert_eq!(info["objects"][0]["name"], json!("Box"));

        let step_path = temp_path("converted", "step");
        let converted = convert_file(&obj_path, &step_path, None).unwrap();
        assert_eq!(converted["mesh_count"], json!(1));
        assert!(step_path.exists());

        let _ = std::fs::remove_file(&obj_path);
        let _ = std::fs::remove_file(&step_path);
    }

    #[test]
    fn unknown_and_empty_commands_error() {
        let mut doc = SceneDoc::default();
        assert!(doc.apply_command("Frobnicate 1").is_err());
        assert!(doc.apply_command("  ").is_err());
        assert!(doc.apply_command("Move 1,2,3").is_err());
        assert!(doc.apply_command("PushPull 99 1").is_err());
    }

    #[test]
    fn beam_arcplane_sweeprect_and_arraypolar() {
        let mut doc = SceneDoc::default();
        // Beam: 10 long, 2 x 3 section -> volume 60.
        doc.apply_command("Beam 0,0,0 10,0,0 2 3").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx(doc.volume(), 60.0);

        // Half-circle arc (r=5, length ~15.7) swept 2 x 2 -> ~62.8.
        doc.apply_command("ArcPlane 0,0,0 0,1,0 5 0 180 16").unwrap();
        assert_eq!(doc.curves.len(), 1);
        doc.apply_command("SweepRect 2 2").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        let sweep_vol = doc.volume() - 60.0;
        assert!(
            sweep_vol > 58.0 && sweep_vol < 66.0,
            "sweep volume {sweep_vol}"
        );

        // Polar array replaces the sweep with 4 merged copies.
        doc.apply_command("ArrayPolar 4 360").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        let total = doc.volume();
        assert!(total > 290.0 && total < 330.0, "array volume {total}");
    }

    #[test]
    fn copy_arraylinear_and_script_comments() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Copy").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        approx(doc.volume(), 16.0);

        // Linear array of 3 replaces the copy: 8 + 3*8 = 32.
        doc.apply_command("ArrayLinear 3 10,0,0").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        approx(doc.volume(), 32.0);

        let mut scripted = SceneDoc::default();
        scripted
            .apply_script("# heading comment\n\nBox 2 2 2 // trailing comment\n// another\nWhat")
            .unwrap();
        assert_eq!(scripted.meshes.len(), 1);
        approx(scripted.volume(), 8.0);
        assert!(scripted.apply_script("# only comments\n// nothing else").is_err());
        assert!(scripted.apply_command("Duplicate").is_ok());
        assert_eq!(scripted.meshes.len(), 2);
    }

    #[test]
    fn summary_reports_nurbs_face_stats_and_step_mode() {
        // Empty and faceted-only documents export faceted STEP.
        let mut empty = SceneDoc::default();
        assert_eq!(empty.summary()["step_mode"], json!("faceted_mesh"));
        empty.meshes.push(tomo_geom::make_box(1.0, 1.0, 1.0, Vec3::zero()));
        assert_eq!(empty.summary()["step_mode"], json!("faceted_mesh"));
        assert_eq!(empty.summary()["nurbs_face_count"], json!(0));
        assert_eq!(empty.summary()["trimmed_face_count"], json!(0));

        // A NURBS box solid: 1 solid, 6 untrimmed faces.
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 3 4").unwrap();
        let summary = doc.summary();
        assert_eq!(summary["nurbs_solid_count"], json!(1));
        assert_eq!(summary["nurbs_face_count"], json!(6));
        assert_eq!(summary["trimmed_face_count"], json!(0));
        assert_eq!(summary["nurbs_curve_count"], json!(0));
        assert_eq!(summary["step_mode"], json!("nurbs_brep"));

        // A face carrying exact UV trim loops counts as trimmed.
        let surface = doc.nurbs_solids[0].faces[0].surface.clone();
        let uv = vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]];
        let trimmed_face = tomo_nurbs::BrepFace::from_uv_loops(surface, uv, false).unwrap();
        doc.nurbs_solids[0].faces.push(trimmed_face);
        let summary = doc.summary();
        assert_eq!(summary["nurbs_face_count"], json!(7));
        assert_eq!(summary["trimmed_face_count"], json!(1));

        // NURBS curves alone also select the exact STEP flavour.
        let mut curves_only = SceneDoc::default();
        curves_only.apply_command("Rectangle 2 2").unwrap();
        assert_eq!(curves_only.nurbs_curves.len(), 1);
        assert_eq!(curves_only.summary()["step_mode"], json!("nurbs_brep"));
        assert_eq!(curves_only.summary()["nurbs_solid_count"], json!(0));
    }

    #[test]
    fn box_nurbs_step_export_is_real_b_spline() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 5 6").unwrap();
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert_eq!(doc.summary()["nurbs_solid_count"], json!(1));
        approx(doc.volume(), 120.0);

        // Move transforms the stored B-Rep solid with the display mesh.
        doc.apply_command("Move 10,0,0").unwrap();
        approx(doc.nurbs_solids[0].bounding_box().min.x, 8.0);

        let step_path = temp_path("nurbs_box", "step");
        doc.export_to(&step_path).unwrap();
        let text = std::fs::read_to_string(&step_path).unwrap();
        assert!(
            text.contains("B_SPLINE_SURFACE_WITH_KNOTS"),
            "missing B-spline surface in STEP:\n{text}"
        );
        assert!(text.contains("ADVANCED_FACE"));
        let _ = std::fs::remove_file(&step_path);
    }

    #[test]
    fn subd_box_extrude_to_nurbs_step_export() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2; SubDExtrude 0 1.5; ToNURBS")
            .unwrap();
        assert_eq!(doc.subd_meshes.len(), 1);
        assert_eq!(doc.summary()["subd_count"], json!(1));
        assert!(!doc.nurbs_solids.is_empty());

        let step_path = temp_path("subd_tonurbs", "step");
        doc.export_to(&step_path).unwrap();
        let text = std::fs::read_to_string(&step_path).unwrap();
        assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
        assert!(text.contains("ADVANCED_FACE"));
        let _ = std::fs::remove_file(&step_path);
    }

    #[test]
    fn subd_sphere_tab_toggles_triangle_counts() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDSphere 2").unwrap();
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_smooth);
        let smooth_tris = doc.meshes.last().unwrap().triangle_count();

        doc.apply_command("SubDTab").unwrap();
        assert!(!doc.subd_smooth);
        let box_tris = doc.meshes.last().unwrap().triangle_count();
        assert!(
            box_tris < smooth_tris,
            "box triangles {box_tris} should be below smooth {smooth_tris}"
        );

        doc.apply_command("ToggleSubD").unwrap();
        assert!(doc.subd_smooth);
        assert_eq!(doc.meshes.last().unwrap().triangle_count(), smooth_tris);
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        mesh_volume_and_area(mesh).0.abs()
    }

    fn approx_tol(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    /// Two overlapping 4x4x4 boxes offset by 2 along x: overlap
    /// 2*4*4 = 32, so union = 96, intersection = 32, A-B = 32.
    fn overlapping_boxes() -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("Box 4 4 4 2,0,0").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        approx_tol(doc.volume(), 128.0, 1e-3);
        doc
    }

    #[test]
    fn cli_boolean_difference_reduces_box_volume() {
        // Default operands: last two meshes, first minus second.
        let mut doc = overlapping_boxes();
        doc.apply_command("BooleanDifference").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 32.0, 1e-3);
        assert!(doc.volume() < 64.0, "difference must shrink box A");
        assert_eq!(doc.meshes[0].name, "Box_difference");

        // Explicit operands resolved by name (second name disambiguated).
        let mut doc = overlapping_boxes();
        doc.meshes[1].name = "Cutter".to_string();
        doc.apply_command("BooleanDifference Box Cutter").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 32.0, 1e-3);

        // Alias + reversed order: B - A is the mirror half, also 32.
        let mut doc = overlapping_boxes();
        doc.meshes[0].name = "Left".to_string();
        doc.meshes[1].name = "Right".to_string();
        doc.apply_command("Subtract Right Left").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 32.0, 1e-3);
        assert_eq!(doc.meshes[0].name, "Right_difference");
    }

    #[test]
    fn cli_boolean_union_and_intersection() {
        let mut doc = overlapping_boxes();
        doc.meshes[0].color = [10, 20, 30];
        doc.meshes[0].opacity = 0.5;
        doc.apply_command("BooleanUnion").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 96.0, 1e-3);
        assert_eq!(doc.meshes[0].name, "Box_union");
        // a's PBR material is preserved on the result.
        assert_eq!(doc.meshes[0].color, [10, 20, 30]);
        approx_tol(f64::from(doc.meshes[0].opacity), 0.5, 1e-6);

        let mut doc = overlapping_boxes();
        doc.apply_command("BooleanIntersection").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 32.0, 1e-3);
        assert_eq!(doc.meshes[0].name, "Box_intersection");

        // Errors: fewer than two meshes, unknown operand name.
        let mut doc = SceneDoc::default();
        assert!(doc.apply_command("BooleanUnion").is_err());
        doc.apply_command("Box 2 2 2").unwrap();
        assert!(doc.apply_command("Union").is_err());
        doc.apply_command("Box 2 2 2 5,0,0").unwrap();
        assert!(doc.apply_command("BooleanUnion NoSuchMesh Box").is_err());
        assert_eq!(doc.meshes.len(), 2, "failed op must not drop meshes");
    }

    #[test]
    fn cli_slice_plane_creates_two_halves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        // Numeric form: origin (0,0,0), normal (0,0,1), capped.
        doc.apply_command("SlicePlane 0 0 0 0 0 1").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.meshes[0].name, "Box_front");
        assert_eq!(doc.meshes[1].name, "Box_back");
        approx_tol(mesh_volume(&doc.meshes[0]), 32.0, 1e-3);
        approx_tol(mesh_volume(&doc.meshes[1]), 32.0, 1e-3);
        approx_tol(doc.volume(), 64.0, 1e-3);

        // Vector form with an uncapped cut on the last mesh.
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("SlicePlane 0,0,0 1,0,0 nocap").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        // Uncapped halves are open shells: their signed volumes still
        // sum to the original block volume.
        approx_tol(
            mesh_volume(&doc.meshes[0]) + mesh_volume(&doc.meshes[1]),
            64.0,
            1e-3,
        );

        // Defaults: SlicePlane with no arguments cuts z=0, capped.
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("SlicePlane").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        approx_tol(doc.volume(), 8.0, 1e-3);
        assert!(SceneDoc::default().apply_command("SlicePlane").is_err());
    }

    #[test]
    fn cli_set_material_applies_pbr_glass() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 1 1 1 10,0,0").unwrap();
        doc.apply_command("SetMaterial 180 220 255 0.35 0.1 0").unwrap();
        // No selection list: only the last mesh is targeted.
        assert_eq!(doc.meshes[0].color, [192, 192, 192]);
        let mesh = &doc.meshes[1];
        assert_eq!(mesh.color, [180, 220, 255]);
        approx_tol(f64::from(mesh.opacity), 0.35, 1e-6);
        approx_tol(f64::from(mesh.roughness), 0.1, 1e-6);
        approx_tol(f64::from(mesh.metalness), 0.0, 1e-6);

        // Defaults for the optional PBR arguments.
        doc.apply_command("Material 255 0 0").unwrap();
        let mesh = &doc.meshes[1];
        assert_eq!(mesh.color, [255, 0, 0]);
        approx_tol(f64::from(mesh.opacity), 1.0, 1e-6);
        approx_tol(f64::from(mesh.roughness), 0.55, 1e-6);

        // Out-of-range color and missing mesh are errors.
        assert!(doc.apply_command("SetMaterial 256 0 0").is_err());
        assert!(doc.apply_command("SetMaterial 1 2").is_err());
        assert!(SceneDoc::default().apply_command("PBR 1 2 3").is_err());
    }

    #[test]
    fn cli_set_material_round_trips_through_obj_mtl() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("SetMaterial 200 100 50 0.35 0.1 0.25").unwrap();

        let obj_path = temp_path("setmaterial", "obj");
        doc.export_to(&obj_path).unwrap();
        let mtl_path = obj_path.with_extension("mtl");
        let mtl_text = std::fs::read_to_string(&mtl_path).unwrap();
        assert!(mtl_text.contains("newmtl mat_0"), "{mtl_text}");
        // Kd is the u8 color scaled to 0..1 (200/255, 100/255, 50/255).
        assert!(
            mtl_text.contains("Kd 0.784314 0.392157 0.196078"),
            "{mtl_text}"
        );
        assert!(mtl_text.contains("d 0.3500"), "{mtl_text}");
        assert!(mtl_text.contains("Pr 0.100"), "{mtl_text}");
        assert!(mtl_text.contains("Pm 0.250"), "{mtl_text}");

        let imported = load_any(&obj_path, None).unwrap();
        assert_eq!(imported.meshes.len(), 1);
        let mesh = &imported.meshes[0];
        for (got, want) in mesh.color.iter().zip([200u8, 100, 50]) {
            assert!(
                (*got as i32 - want as i32).abs() <= 1,
                "color {got} should round-trip to {want}"
            );
        }
        approx_tol(f64::from(mesh.opacity), 0.35, 1e-3);
        approx_tol(f64::from(mesh.roughness), 0.1, 1e-3);
        approx_tol(f64::from(mesh.metalness), 0.25, 1e-3);
        approx_tol(imported.volume(), 8.0, 1e-3);

        let _ = std::fs::remove_file(&obj_path);
        let _ = std::fs::remove_file(&mtl_path);
    }

    #[test]
    fn cli_subd_crease_and_remove_crease() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDPlane 2 2").unwrap();
        assert!(doc.subd_meshes[0].creases.is_empty());

        // No arguments: every edge of face 0 at the default weight 2.0.
        doc.apply_command("SubDCrease").unwrap();
        assert_eq!(doc.subd_meshes[0].creases.len(), 4);
        assert!(doc
            .subd_meshes[0]
            .creases
            .values()
            .all(|&w| (w - 2.0).abs() < 1e-9));

        doc.apply_command("SubDRemoveCrease").unwrap();
        assert!(doc.subd_meshes[0].creases.is_empty());

        // Legacy single-edge form keeps working.
        doc.apply_command("SubDCrease 0 1 0.5").unwrap();
        assert_eq!(
            doc.subd_meshes[0].creases.values().copied().collect::<Vec<f64>>(),
            vec![0.5]
        );
        doc.apply_command("RemoveCrease").unwrap();
        assert!(doc.subd_meshes[0].creases.is_empty());

        // Comma vertex-pair form and the bare `Crease <weight>` alias.
        doc.apply_command("SubDCrease 0,2 0.75").unwrap();
        assert_eq!(
            doc.subd_meshes[0].creases.values().copied().collect::<Vec<f64>>(),
            vec![0.75]
        );
        doc.apply_command("SubDRemoveCrease").unwrap();
        doc.apply_command("Crease 3.5").unwrap();
        assert_eq!(doc.subd_meshes[0].creases.len(), 4);
        assert!(doc
            .subd_meshes[0]
            .creases
            .values()
            .all(|&w| (w - 3.5).abs() < 1e-9));
    }

    #[test]
    fn cli_subd_scale_face_tapers_top() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        // Face 0 of a SubDBox is the top face (z = +1).
        let face = doc.subd_meshes[0].faces[0].clone();
        let mut centre = Vec3::zero();
        for &index in &face {
            centre = centre + doc.subd_meshes[0].vertices[index];
        }
        centre = centre.scale(1.0 / (face.len() as f64));
        let before: Vec<Vec3> = face
            .iter()
            .map(|&index| doc.subd_meshes[0].vertices[index])
            .collect();

        doc.apply_command("SubDScaleFace 0 0.5").unwrap();
        for (&index, &old) in face.iter().zip(&before) {
            let new = doc.subd_meshes[0].vertices[index];
            let expected = centre + (old - centre).scale(0.5);
            approx_tol(new.x, expected.x, 1e-9);
            approx_tol(new.y, expected.y, 1e-9);
            approx_tol(new.z, expected.z, 1e-9);
            approx_tol(new.z, 1.0, 1e-9);
        }

        // Defaults: face 0, factor 0.6.
        let before_default = doc.subd_meshes[0].vertices[face[0]];
        doc.apply_command("SubDScaleFace").unwrap();
        let after_default = doc.subd_meshes[0].vertices[face[0]];
        let expected = centre + (before_default - centre).scale(0.6);
        approx_tol(after_default.x, expected.x, 1e-9);
        approx_tol(after_default.y, expected.y, 1e-9);
        approx_tol(after_default.z, 1.0, 1e-9);

        assert!(doc.apply_command("SubDScaleFace 99 0.5").is_err());
    }

    #[test]
    fn subd_extrude_never_replaces_an_earlier_display_after_slice() {
        for (first, second) in [(4, 2), (2, 2)] {
            let mut doc = SceneDoc::default();
            doc.apply_command(&format!("SubDBox {first} 2 2")).unwrap();
            doc.apply_command(&format!("SubDBox {second} 2 2")).unwrap();
            doc.apply_command("SlicePlane 0 0 0 0 0 1").unwrap();
            assert_eq!(doc.meshes.len(), 3);
            let before = serde_json::to_vec(&doc).unwrap();
            let result = doc.apply_command("SubDExtrude 0 1");
            let unchanged = before == serde_json::to_vec(&doc).unwrap();
            assert!(result.is_err() && unchanged, "{result:?}, unchanged={unchanged}");
        }
    }

    #[test]
    fn subd_extrude_keeps_the_first_box_and_only_updates_the_second() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 4 2 2").unwrap();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        let first = doc.meshes[0].clone();
        let second = doc.meshes[1].clone();
        doc.apply_command("SubDExtrude 0 1").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.meshes[0], first);
        assert_ne!(doc.meshes[1].positions, second.positions);
        assert_eq!(doc.subd_meshes[0].faces.len(), 6);
        assert_eq!(doc.subd_meshes[1].faces.len(), 10);
    }

    #[test]
    fn subd_extrude_rejects_reordered_or_indistinguishable_displays() {
        for width in [4, 2] {
            let mut doc = SceneDoc::default();
            doc.apply_command(&format!("SubDBox {width} 2 2")).unwrap();
            doc.apply_command("SubDBox 2 2 2").unwrap();
            doc.meshes.swap(0, 1);
            let before = serde_json::to_vec(&doc).unwrap();
            assert!(doc.apply_command("SubDExtrude 0 1").is_err());
            assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
        }
    }

    #[test]
    fn cli_subd_delete_face_opens_cage() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 6);
        assert!(doc.subd_meshes[0].is_closed());

        // Default face index 0.
        doc.apply_command("SubDDeleteFace").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 5);
        assert!(!doc.subd_meshes[0].is_closed());

        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        doc.apply_command("DeleteFace 5").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 5);
        assert!(doc.apply_command("SubDDeleteFace 99").is_err());
        assert_eq!(doc.subd_meshes[0].faces.len(), 5);
    }

    #[test]
    fn cli_subd_subdivide_quadruples_control_faces() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDPlane 2 2 2 2").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 4);

        // Default is one level: 4 control faces become 16.
        doc.apply_command("SubDSubdivide").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 16);

        doc.apply_command("SubDSubdivide 1").unwrap();
        assert_eq!(doc.subd_meshes[0].faces.len(), 64);
    }

    #[test]
    fn cli_subd_ops_report_error_when_no_subd_present() {
        let mut doc = SceneDoc::default();
        for command in [
            "SubDCrease",
            "SubDCrease 2.0",
            "SubDCrease 0 1 0.5",
            "SubDRemoveCrease",
            "SubDScaleFace",
            "SubDScaleFace 0 0.5",
            "SubDDeleteFace",
            "SubDDeleteFace 0",
            "SubDSubdivide",
            "SubDSubdivide 1",
        ] {
            let error = doc.apply_command(command).unwrap_err();
            assert!(error.contains("SubD"), "{command}: {error}");
        }
        assert!(doc.subd_meshes.is_empty() && doc.meshes.is_empty());
    }

    #[test]
    fn scene_management_state_round_trips_json() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Block Widget").unwrap();
        doc.apply_command("Insert Widget 5,0,0").unwrap();
        doc.apply_command("Insert Widget 10,0,0").unwrap();
        doc.apply_command("SelAll").unwrap();
        doc.apply_command("Group Wooden").unwrap();
        doc.apply_command("Layer Wooden").unwrap();
        doc.apply_command("Hide").unwrap();
        doc.apply_command("Lock").unwrap();
        doc.apply_command("CPlane front").unwrap();

        let path = temp_path("scene_mgmt", "json");
        doc.save(&path).unwrap();
        let loaded = SceneDoc::load(&path).unwrap();
        assert_eq!(loaded, doc);
        assert_eq!(loaded.selection.len(), 2);
        assert_eq!(loaded.groups["Wooden"].len(), 2);
        assert_eq!(loaded.blocks.len(), 1);
        assert_eq!(loaded.block_instances.len(), 2);
        assert_eq!(loaded.layers.len(), 1);
        assert_eq!(loaded.hidden.len(), 2);
        assert_eq!(loaded.locked.len(), 2);
        assert_eq!(loaded.cplane.normal, Vec3::unit_y());
        let _ = std::fs::remove_file(&path);
    }
}
