//! Scene document, JSON/blueprint loading, geometry commands and export.
//!
//! A [`SceneDoc`] is the CLI/MCP interchange format: a versioned list of
//! triangle meshes and sampled curves serialised as plain JSON. Blueprint
//! graphs can be evaluated into a `SceneDoc`, and CAD files (STEP/OBJ, and
//! IGES through FreeCAD) can be imported into one.

mod commands;
mod export;

pub use export::{
    apply_param_overrides, convert_file, doc_from_json_value_with_params,
    eval_blueprint_graph, inspect_path_with_sections, load_any, load_blueprint,
    parse_section_heights,
};

use std::path::Path;

use openrhino_geom::{mesh_volume_and_area, BoundingBox, Curve, TriMesh, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub type CliResult<T> = Result<T, String>;

fn default_version() -> String {
    "1.0".to_string()
}

/// A versioned scene: the meshes and curves produced by a blueprint graph,
/// the `cmd` command language, or a CAD import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneDoc {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub meshes: Vec<TriMesh>,
    #[serde(default)]
    pub curves: Vec<Curve>,
}

impl Default for SceneDoc {
    fn default() -> Self {
        Self {
            version: default_version(),
            meshes: Vec::new(),
            curves: Vec::new(),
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
            "object_count": self.meshes.len() + self.curves.len(),
            "vertex_count": self.vertex_count(),
            "vertices": self.vertex_count(),
            "triangle_count": self.triangle_count(),
            "triangles": self.triangle_count(),
            "bbox": self.bounding_box().as_ref().map(bbox_value),
            "volume": volume,
            "surface_area": surface_area,
            "area": surface_area,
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

pub fn load_scene_json(path: &Path) -> CliResult<SceneDoc> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse scene JSON {}: {e}", path.display()))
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
            "openrhino_cli_scene_{}_{}_{}.{}",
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
        assert!(std::fs::read_to_string(&stl_path)
            .unwrap()
            .starts_with("solid"));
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
}
