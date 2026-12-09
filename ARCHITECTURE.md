# OpenRhino-RS Architecture & Cross-Crate Contracts

Target platform: **Windows (x86_64)**, Rust workspace + Tauri v2 + React/TypeScript + Three.js + UE-Blueprint-style Parametric Graph Editor + FreeCAD Live Bridge.

## 1. `crates/openrhino-geom` Public API Contract

All coordinates use right-handed Z-up CAD convention (matching Rhino and FreeCAD): X = Right, Y = Depth/Forward, Z = Up.

### Types exported from `openrhino_geom`
- `Vec3`: `[f64; 3]` wrapper or struct `{ pub x: f64, pub y: f64, pub z: f64 }` (deriving `Debug, Clone, Copy, PartialEq, Serialize, Deserialize`) with helper methods (`new`, `zero`, `unit_x`, `unit_y`, `unit_z`, `add`, `sub`, `scale`, `dot`, `cross`, `length`, `normalize`, `lerp`, `distance`, `rotate_z`, `rotate_axis`).
- `Plane`: `{ pub origin: Vec3, pub x_axis: Vec3, pub y_axis: Vec3, pub normal: Vec3 }` with `Plane::xy()`, `Plane::xz()`, `Plane::yz()`, `Plane::from_origin_normal(origin, normal)`, `point_at(u, v) -> Vec3`.
- `BoundingBox`: `{ pub min: Vec3, pub max: Vec3 }` with `empty()`, `expand(Vec3)`, `merge(&BoundingBox)`, `center()`, `size()`.
- `Curve`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct Curve {
      pub points: Vec<Vec3>,
      pub closed: bool,
      pub kind: CurveKind, // Polyline, Line, Circle, Arc, Rectangle, Polygon, Nurbs, Helix
  }
  ```
  Methods: `line`, `circle`, `rectangle`, `polygon`, `arc`, `helix`, `nurbs_cubic` (De Boor / Catmull-Rom / cubic B-spline evaluation), `length`, `sample(n)`, `translate`, `rotate_z`, `scale`, `centroid`, `bounding_box`.
- `TriMesh`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct TriMesh {
      pub id: String,
      pub name: String,
      pub layer: String,
      pub color: [u8; 3],
      pub positions: Vec<[f32; 3]>,
      pub normals: Vec<[f32; 3]>,
      pub indices: Vec<u32>,
      pub edges: Vec<[f32; 3]>, // pairs of points for clean Rhino wireframe/isocurve lines
  }
  ```
  Methods: `new`, `with_name`, `with_color`, `with_layer`, `compute_flat_normals`, `compute_smooth_normals`, `merge(&TriMesh)`, `translate(Vec3)`, `rotate_z_deg(f64, Vec3)`, `scale(Vec3, Vec3)`, `bounding_box() -> BoundingBox`, `triangle_count() -> usize`, `vertex_count() -> usize`.
- `solid` constructors (all returning `TriMesh` with valid normals & feature wireframe `edges`):
  - `make_box(width: f64, depth: f64, height: f64, center: Vec3) -> TriMesh`
  - `make_cylinder(radius: f64, height: f64, segments: usize, base_center: Vec3) -> TriMesh`
  - `make_sphere(radius: f64, u_segments: usize, v_segments: usize, center: Vec3) -> TriMesh`
  - `extrude_curve(curve: &Curve, direction: Vec3, cap: bool) -> TriMesh`
  - `revolve_curve(curve: &Curve, axis_origin: Vec3, axis_dir: Vec3, angle_deg: f64, segments: usize) -> TriMesh`
  - `loft_curves(curves: &[Curve], cap: bool) -> TriMesh`
  - `pipe_curve(curve: &Curve, radius: f64, radial_segments: usize, cap: bool) -> TriMesh`
  - `linear_array(mesh: &TriMesh, count: usize, step: Vec3) -> TriMesh`
  - `polar_array(mesh: &TriMesh, count: usize, center: Vec3, total_angle_deg: f64) -> TriMesh`
  - `twist_mesh(mesh: &TriMesh, total_angle_deg: f64) -> TriMesh`
  - `merge_meshes(meshes: &[TriMesh], name: &str) -> TriMesh`
- `io`:
  - `export_step_ap214(meshes: &[TriMesh], curves: &[Curve], path: &std::path::Path) -> Result<(), GeomError>`
  - `to_step_ap214_string(meshes: &[TriMesh], curves: &[Curve]) -> String`
  - `import_step_basic(path: &std::path::Path) -> Result<(Vec<TriMesh>, Vec<Curve>), GeomError>`
  - `export_iges(meshes: &[TriMesh], curves: &[Curve], path: &std::path::Path) -> Result<(), GeomError>`
  - `to_iges_string(meshes: &[TriMesh], curves: &[Curve]) -> String`
  - `export_obj(meshes: &[TriMesh], path: &std::path::Path) -> Result<(), GeomError>`
  - `export_stl_ascii(meshes: &[TriMesh], path: &std::path::Path) -> Result<(), GeomError>`
  - `import_obj(path: &std::path::Path) -> Result<Vec<TriMesh>, GeomError>`

## 2. `crates/openrhino-blueprint` Public API Contract

A **UE-Blueprint-inspired** parametric graph engine that simplifies Grasshopper:
- Explicit **Exec** pins (white chevron arrows) for top-level construction order & outputs (`OnBuild` -> geometry nodes -> `ViewportOutput` / `ExportSTEP` / `SendToFreeCAD`), while pure math/curve/param nodes evaluate lazily on demand just like UE Blueprint Pure Functions!
- No opaque Grasshopper DataTree graft/flatten gymnastics — simple flat typed values + `GeometryList` / `CurveList` / `NumberList` + explicit `ForLoop` / `Array` nodes.

### Types exported from `openrhino_blueprint`
- `PinType`: `Exec | Float | Int | Bool | String | Vec3 | Plane | Curve | Geometry | FloatList | CurveList | GeometryList`
- `PinDirection`: `Input | Output`
- `PinDef`: `{ id: String, name: String, pin_type: PinType, direction: PinDirection, default_value: Option<PinValue> }`
- `PinValue`: tagged enum (`#[serde(tag = "kind", content = "value")]`) supporting `Exec`, `Float(f64)`, `Int(i64)`, `Bool(bool)`, `String(String)`, `Vec3(Vec3)`, `Plane(Plane)`, `Curve(Curve)`, `Geometry(TriMesh)`, `FloatList(Vec<f64>)`, `CurveList(Vec<Curve>)`, `GeometryList(Vec<TriMesh>)`.
- `NodeCategory`: `Event | Input | Math | Flow | Curve | Solid | Transform | Output | FreeCAD`
- `NodeSpec`: `{ kind: String, title: String, category: NodeCategory, is_pure: bool, description: String, inputs: Vec<PinDef>, outputs: Vec<PinDef> }`
- `NodeInstance`: `{ id: String, kind: String, position: [f64; 2], params: HashMap<String, PinValue>, label: Option<String> }`
- `Wire`: `{ id: String, from_node: String, from_pin: String, to_node: String, to_pin: String }`
- `BlueprintGraph`: `{ version: String, name: String, description: String, nodes: Vec<NodeInstance>, wires: Vec<Wire> }`
- `EvalDiagnostic`: `{ node_id: Option<String>, severity: String, message: String }`
- `NodeTiming`: `{ node_id: String, duration_us: u64 }`
- `EvaluationResult`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct EvaluationResult {
      pub meshes: Vec<TriMesh>,
      pub curves: Vec<Curve>,
      pub diagnostics: Vec<EvalDiagnostic>,
      pub timings: Vec<NodeTiming>,
      pub total_duration_ms: f64,
      pub freecad_sync_requested: bool,
      pub step_export_path: Option<String>,
  }
  ```
- Functions:
  - `node_catalog() -> Vec<NodeSpec>`
  - `evaluate_graph(graph: &BlueprintGraph) -> EvaluationResult`
  - `preset_blueprints() -> Vec<BlueprintGraph>` (includes: `"Twisted Parametric Tower"`, `"Ribbed Pavilion"`, `"Parametric Flange (FreeCAD Ready)"`)

## 3. `crates/openrhino-freecad` Public API Contract

Windows-first FreeCAD integration crate:
- `FreeCadInstall`: `{ found: bool, freecad_cmd: Option<String>, freecad_gui: Option<String>, version: Option<String>, macro_dir: Option<String> }`
- `detect_freecad(custom_path: Option<&str>) -> FreeCadInstall`
- `SyncReport`: `{ ok: bool, method: String, step_path: String, message: String, stdout: String, stderr: String }`
- `sync_to_freecad(meshes: &[TriMesh], curves: &[Curve], custom_path: Option<&str>, launch_gui: bool) -> SyncReport`
- `import_via_freecad(input_path: &Path, custom_path: Option<&str>) -> Result<Vec<TriMesh>, FreeCadError>` (uses FreeCADCmd to tessellate exact STEP/IGES/FCStd to OBJ/mesh, with automatic fallback to `openrhino_geom::io::import_step_basic` / `import_obj` when FreeCAD is not installed!)
- `boolean_via_freecad(op: BooleanOp, a: &TriMesh, b: &TriMesh, custom_path: Option<&str>) -> Result<TriMesh, FreeCadError>` (`Union | Difference | Intersection`)
- `live_sync_macro_source() -> &'static str` & `install_live_sync_macro(custom_macro_dir: Option<&str>) -> Result<PathBuf, FreeCadError>`
