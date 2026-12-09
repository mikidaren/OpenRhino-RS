/*
 * OpenRhino-RS frontend <-> Rust bridge.
 *
 * In the Tauri desktop app every call is forwarded to the Rust core in
 * `apps/desktop/src-tauri/src/lib.rs` via `invoke` from `@tauri-apps/api/core`.
 *
 * In a plain browser (`vite preview` / `vite dev` without Tauri) there is no
 * Rust core, so this module provides a genuine lightweight JavaScript
 * fallback instead of stubs:
 *   - the full 41-node catalog (mirroring `openrhino-blueprint`),
 *   - all three presets, including the Twisted Parametric Tower,
 *   - a lazy pure-node / exec-pin graph evaluator with live parametric
 *     box / cylinder / sphere / twisted-tower-loft / pipe / array mesh
 *     generators, so dragging sliders in browser mode updates the Three.js
 *     viewport immediately,
 *   - browser file downloads for STEP / IGES / OBJ exports,
 *   - OBJ import from http(s) URLs.
 * FreeCAD operations cannot work from a browser sandbox; they report that
 * honestly (status reports "not found", sync downloads the STEP file,
 * macro installation throws a descriptive error).
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  BlueprintGraph,
  BooleanOp,
  CurveData,
  EvalDiagnostic,
  EvaluationResult,
  FreeCadInstall,
  NodeCategory,
  NodeInstance,
  NodeSpec,
  NodeTiming,
  PinDef,
  PinDirection,
  PinType,
  PinValue,
  Plane,
  SyncReport,
  TriMeshData,
  Vec3,
  Wire,
} from "../types/blueprint";

/* ===================================================================== */
/* Public API                                                             */
/* ===================================================================== */

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getCatalog(): Promise<NodeSpec[]> {
  if (isTauriRuntime()) {
    return invoke<NodeSpec[]>("get_catalog");
  }
  return buildCatalog();
}

export async function getPresets(): Promise<BlueprintGraph[]> {
  if (isTauriRuntime()) {
    return invoke<BlueprintGraph[]>("get_presets");
  }
  return buildPresets();
}

export async function evaluateBlueprint(graph: BlueprintGraph): Promise<EvaluationResult> {
  if (isTauriRuntime()) {
    return invoke<EvaluationResult>("evaluate_blueprint", { graph });
  }
  return new BrowserEvaluator(graph).run();
}

export async function exportStep(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_step", { meshes, curves, path });
  }
  return downloadText(
    ensureExtension(path, ".step"),
    meshesToStep(meshes, curves),
    "model/step",
  );
}

export async function exportIges(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_iges", { meshes, curves, path });
  }
  return downloadText(
    ensureExtension(path, ".iges"),
    meshesToIges(meshes, curves),
    "model/iges",
  );
}

export async function exportObj(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_obj", { meshes, path });
  }
  return downloadText(ensureExtension(path, ".obj"), meshesToObj(meshes), "text/plain");
}

export async function importCad(
  path: string,
  customFreecadPath?: string,
): Promise<TriMeshData[]> {
  if (isTauriRuntime()) {
    return invoke<TriMeshData[]>("import_cad", {
      path,
      customFreecadPath: customFreecadPath ?? null,
    });
  }
  // Browser preview cannot read local files. It can, however, fetch an OBJ
  // document over http(s) and parse it into meshes.
  if (/^https?:\/\//i.test(path.trim())) {
    const response = await fetch(path.trim());
    if (!response.ok) {
      throw new Error(`Failed to fetch ${path} (HTTP ${response.status}).`);
    }
    const text = await response.text();
    const meshes = parseObjText(text, path.trim().split(/[\\/]/).pop() ?? "imported.obj");
    if (meshes.length === 0) {
      throw new Error(`No OBJ geometry found at ${path}.`);
    }
    return meshes;
  }
  throw new Error(
    `Browser preview cannot read local CAD files ("${path}"). ` +
      "Run the Tauri desktop app for STEP/IGES/FCStd import, or pass an http(s) .obj URL.",
  );
}

export async function getFreeCadStatus(customPath?: string): Promise<FreeCadInstall> {
  if (isTauriRuntime()) {
    return invoke<FreeCadInstall>("freecad_status", {
      customPath: customPath ?? null,
    });
  }
  void customPath; // a browser cannot probe a local FreeCAD installation
  return {
    found: false,
    freecad_cmd: null,
    freecad_gui: null,
    version: null,
    macro_dir: null,
  };
}

export async function syncToFreeCad(
  meshes: TriMeshData[],
  curves: CurveData[],
  customPath?: string,
  launchGui?: boolean,
): Promise<SyncReport> {
  if (isTauriRuntime()) {
    return invoke<SyncReport>("freecad_sync", {
      meshes,
      curves,
      customPath: customPath ?? null,
      launchGui: launchGui ?? false,
    });
  }
  void customPath;
  void launchGui;
  // Browser fallback: hand the STEP file to the user as a download, which
  // they can open in FreeCAD manually.
  const stepPath = downloadText("live_sync.step", meshesToStep(meshes, curves), "model/step");
  return {
    ok: true,
    method: "browser_download",
    step_path: stepPath,
    message:
      "Browser preview cannot drive a local FreeCAD session; " +
      `downloaded "${stepPath}" instead — open it in FreeCAD manually, or use the desktop app for live sync.`,
    stdout: "",
    stderr: "",
  };
}

export async function installFreeCadMacro(customMacroDir?: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("install_freecad_macro", {
      customMacroDir: customMacroDir ?? null,
    });
  }
  void customMacroDir;
  throw new Error(
    "Installing the OpenRhinoLiveSync.FCMacro requires the Tauri desktop app " +
      "(a browser cannot write to the FreeCAD macro folder).",
  );
}

export async function exportStl(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_stl", { meshes, path });
  }
  return downloadText(ensureExtension(path, ".stl"), meshesToStl(meshes), "model/stl");
}

export async function freecadBoolean(
  op: BooleanOp,
  a: TriMeshData,
  b: TriMeshData,
  customPath?: string,
): Promise<TriMeshData> {
  if (isTauriRuntime()) {
    return invoke<TriMeshData>("freecad_boolean", {
      op,
      a,
      b,
      customPath: customPath ?? null,
    });
  }
  void customPath;
  if (op === "Union") {
    const merged = mergeMeshes([a, b], a.name || b.name || "BooleanUnion");
    merged.name = a.name && b.name ? `${a.name} ∪ ${b.name}` : merged.name;
    return merged;
  }
  throw new Error(
    `Boolean ${op} needs the FreeCAD kernel: run the Tauri desktop app (FreeCAD Live Bridge) — ` +
      "the browser preview can only merge meshes for Union and cannot compute a true " +
      `${op} solid.`,
  );
}

/* ===================================================================== */
/* Small shared helpers                                                   */
/* ===================================================================== */

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function ensureExtension(name: string, ext: string): string {
  const base = displayName(name, `openrhino_export${ext}`);
  return base.toLowerCase().endsWith(ext) ? base : `${base}${ext}`;
}

/** Basename of a path typed by the user (handles both / and \\ separators). */
function displayName(path: string, fallback: string): string {
  const clean = path.trim().split(/[\\/]/).filter((s) => s.length > 0).pop();
  return clean && clean.trim() ? clean.trim() : fallback;
}

function downloadText(filename: string, content: string, mime: string): string {
  if (typeof document === "undefined") {
    throw new Error("Browser download is not available in this environment.");
  }
  const name = displayName(filename, "openrhino_export");
  const blob = new Blob([content], { type: `${mime};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return name;
}

function formatNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Number.parseFloat(value.toFixed(6));
  return String(rounded);
}

function finiteOr(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback;
}

function positiveOr(value: number, fallback: number): number {
  const v = finiteOr(value, fallback);
  return v > 0 ? v : fallback;
}

function clampInt(value: number, min: number, max: number): number {
  const v = Math.trunc(finiteOr(value, min));
  return Math.min(max, Math.max(min, v));
}

/* ===================================================================== */
/* PinValue constructors (shared by catalog + presets)                    */
/* ===================================================================== */

const fv = (value: number): PinValue => ({ kind: "Float", value });
const iv = (value: number): PinValue => ({ kind: "Int", value });
const bv = (value: boolean): PinValue => ({ kind: "Bool", value });
const sv = (value: string): PinValue => ({ kind: "String", value });
const vecPin = (x: number, y: number, z: number): PinValue => ({
  kind: "Vec3",
  value: { x, y, z },
});

function emptyCurveData(): CurveData {
  return { points: [], closed: false, kind: "Polyline" };
}

function emptyMeshData(name = ""): TriMeshData {
  return {
    id: "",
    name,
    layer: "Default",
    color: [190, 195, 205],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
}

const emptyCurvePin = (): PinValue => ({ kind: "Curve", value: emptyCurveData() });
const emptyGeometryPin = (): PinValue => ({ kind: "Geometry", value: emptyMeshData("") });

/* ===================================================================== */
/* Browser catalog — mirrors `openrhino-blueprint::node_catalog()`       */
/* ===================================================================== */

function humanize(id: string): string {
  return id
    .split("_")
    .map((word) => (word ? word.charAt(0).toUpperCase() + word.slice(1) : word))
    .join(" ");
}

function pinDef(
  id: string,
  pinType: PinType,
  direction: PinDirection,
  defaultValue: PinValue | null,
): PinDef {
  return { id, name: humanize(id), pin_type: pinType, direction, default_value: defaultValue };
}

const inp = (id: string, pinType: PinType, def: PinValue | null = null): PinDef =>
  pinDef(id, pinType, "Input", def);
const outp = (id: string, pinType: PinType, def: PinValue | null = null): PinDef =>
  pinDef(id, pinType, "Output", def);

function spec(
  kind: string,
  title: string,
  category: NodeCategory,
  isPure: boolean,
  description: string,
  inputs: PinDef[],
  outputs: PinDef[],
): NodeSpec {
  return { kind, title, category, is_pure: isPure, description, inputs, outputs };
}

function buildCatalog(): NodeSpec[] {
  return [
    spec(
      "event.on_build", "Event BeginBuild", "Event", false,
      "Entry point of a blueprint. Fires the exec chain when the graph builds.",
      [], [outp("exec", "Exec")],
    ),
    spec(
      "flow.branch", "Branch", "Flow", false,
      "Executes exactly one of its two exec outputs, depending on the condition input.",
      [inp("exec", "Exec"), inp("condition", "Bool", bv(false))],
      [outp("true_exec", "Exec"), outp("false_exec", "Exec")],
    ),
    spec(
      "flow.sequence", "Sequence", "Flow", false,
      "Executes its three exec outputs sequentially in pin order.",
      [inp("exec", "Exec")],
      [outp("then_0", "Exec"), outp("then_1", "Exec"), outp("then_2", "Exec")],
    ),
    spec(
      "input.float_slider", "Float Slider", "Input", true,
      "Pure float parameter. Configure value/min/max in the node params.",
      [], [outp("value", "Float", fv(0))],
    ),
    spec(
      "input.int_slider", "Int Slider", "Input", true,
      "Pure integer parameter. Configure value/min/max in the node params.",
      [], [outp("value", "Int", iv(0))],
    ),
    spec(
      "input.bool_toggle", "Bool Toggle", "Input", true,
      "Pure boolean parameter. Configure value in the node params.",
      [], [outp("value", "Bool", bv(false))],
    ),
    spec(
      "input.vec3", "Vec3 Input", "Input", true,
      "Pure node combining three float inputs into a Vec3.",
      [inp("x", "Float", fv(0)), inp("y", "Float", fv(0)), inp("z", "Float", fv(0))],
      [outp("vec", "Vec3", vecPin(0, 0, 0))],
    ),
    spec(
      "input.plane", "Plane Input", "Input", true,
      "Pure node building a construction plane from an origin and a normal.",
      [inp("origin", "Vec3", vecPin(0, 0, 0)), inp("normal", "Vec3", vecPin(0, 0, 1))],
      [outp("plane", "Plane")],
    ),
    spec(
      "math.add", "Add", "Math", true, "Pure node: a + b.",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(0))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.sub", "Subtract", "Math", true, "Pure node: a - b.",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(0))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.mul", "Multiply", "Math", true, "Pure node: a * b.",
      [inp("a", "Float", fv(1)), inp("b", "Float", fv(1))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.div", "Divide", "Math", true, "Pure node: a / b (0 when b is 0).",
      [inp("a", "Float", fv(0)), inp("b", "Float", fv(1))], [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.remap", "Remap", "Math", true,
      "Pure node linearly remapping value from [in_min, in_max] to [out_min, out_max].",
      [
        inp("value", "Float", fv(0)), inp("in_min", "Float", fv(0)),
        inp("in_max", "Float", fv(1)), inp("out_min", "Float", fv(0)),
        inp("out_max", "Float", fv(1)),
      ],
      [outp("result", "Float", fv(0))],
    ),
    spec(
      "math.sin_cos", "Sin/Cos", "Math", true,
      "Pure node computing sine and cosine of an angle given in degrees.",
      [inp("angle_deg", "Float", fv(0))],
      [outp("sin", "Float", fv(0)), outp("cos", "Float", fv(1))],
    ),
    spec(
      "math.make_vec3", "Make Vec3", "Math", true,
      "Pure node combining three float inputs into a Vec3.",
      [inp("x", "Float", fv(0)), inp("y", "Float", fv(0)), inp("z", "Float", fv(0))],
      [outp("vec", "Vec3", vecPin(0, 0, 0))],
    ),
    spec(
      "math.break_vec3", "Break Vec3", "Math", true,
      "Pure node splitting a Vec3 into its x, y and z components.",
      [inp("vec", "Vec3", vecPin(0, 0, 0))],
      [outp("x", "Float", fv(0)), outp("y", "Float", fv(0)), outp("z", "Float", fv(0))],
    ),
    spec(
      "curve.line", "Line", "Curve", true,
      "Pure node creating a straight line curve between start and end.",
      [inp("start", "Vec3", vecPin(0, 0, 0)), inp("end", "Vec3", vecPin(1, 0, 0))],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.circle", "Circle", "Curve", true,
      "Pure node creating a closed circular curve in the XY plane at a center.",
      [inp("center", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(5)), inp("segments", "Int", iv(32))],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.rectangle", "Rectangle", "Curve", true,
      "Pure node creating a closed rectangular curve in the XY plane at a center.",
      [inp("center", "Vec3", vecPin(0, 0, 0)), inp("width", "Float", fv(10)), inp("depth", "Float", fv(10))],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.polygon", "Polygon", "Curve", true,
      "Pure node creating a closed regular polygon curve at a center.",
      [inp("center", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(5)), inp("sides", "Int", iv(6))],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.arc", "Arc", "Curve", true,
      "Pure node creating an arc curve between start and end angles in degrees.",
      [
        inp("center", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(5)),
        inp("start_deg", "Float", fv(0)), inp("end_deg", "Float", fv(180)),
        inp("segments", "Int", iv(32)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.helix", "Helix", "Curve", true,
      "Pure node creating a helical curve rising along Z.",
      [
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("radius", "Float", fv(3)),
        inp("height", "Float", fv(10)), inp("turns", "Float", fv(3)),
        inp("segments", "Int", iv(64)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "curve.nurbs_wave", "NURBS Wave", "Curve", true,
      "Pure node creating a smooth wavy arch (rib) curve from cubic NURBS control points.",
      [
        inp("span", "Float", fv(12)), inp("height", "Float", fv(4)),
        inp("amplitude", "Float", fv(0.5)), inp("samples", "Int", iv(48)),
      ],
      [outp("curve", "Curve", emptyCurvePin())],
    ),
    spec(
      "solid.box", "Box", "Solid", true,
      "Pure node creating a box solid centered at a point.",
      [
        inp("width", "Float", fv(2)), inp("depth", "Float", fv(2)),
        inp("height", "Float", fv(2)), inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.cylinder", "Cylinder", "Solid", true,
      "Pure node creating a capped cylinder solid rising from a base point.",
      [
        inp("radius", "Float", fv(1)), inp("height", "Float", fv(2)),
        inp("segments", "Int", iv(32)), inp("base", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.sphere", "Sphere", "Solid", true,
      "Pure node creating a UV sphere solid at a center.",
      [
        inp("radius", "Float", fv(1)), inp("segments", "Int", iv(24)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.cone", "Cone", "Solid", true,
      "Pure node creating a capped cone solid rising from a base point to an apex.",
      [
        inp("radius", "Float", fv(4)), inp("height", "Float", fv(10)),
        inp("segments", "Int", iv(24)), inp("base", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.torus", "Torus", "Solid", true,
      "Pure node creating a torus solid around the Z axis through a center point.",
      [
        inp("major_radius", "Float", fv(6)), inp("minor_radius", "Float", fv(1.8)),
        inp("u_segments", "Int", iv(28)), inp("v_segments", "Int", iv(16)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.plane", "Plane", "Solid", true,
      "Pure node creating a clean rectangular planar surface in the XY plane at a center.",
      [
        inp("width", "Float", fv(20)), inp("depth", "Float", fv(20)),
        inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.extrude", "Extrude", "Solid", true,
      "Pure node extruding a curve along a direction vector into a solid.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("direction", "Vec3", vecPin(0, 0, 1)), inp("cap", "Bool", bv(true)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.revolve", "Revolve", "Solid", true,
      "Pure node revolving a curve around the Z axis into a solid.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("angle_deg", "Float", fv(360)), inp("segments", "Int", iv(32)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.pipe", "Pipe", "Solid", true,
      "Pure node sweeping a circular profile of the given radius along a curve.",
      [
        inp("curve", "Curve", emptyCurvePin()),
        inp("radius", "Float", fv(0.25)), inp("segments", "Int", iv(12)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "solid.loft_tower", "Loft Tower", "Solid", true,
      "Pure node lofting rotated, tapered polygon floor outlines into a tower facade. Also outputs the floor outline curves.",
      [
        inp("radius", "Float", fv(10)), inp("sides", "Int", iv(6)),
        inp("height", "Float", fv(48)), inp("floors", "Int", iv(16)),
        inp("twist_deg", "Float", fv(115)), inp("taper", "Float", fv(0.65)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin()), outp("curves", "CurveList")],
    ),
    spec(
      "transform.move", "Move", "Transform", true,
      "Pure node translating a geometry by an offset vector.",
      [inp("geometry", "Geometry", emptyGeometryPin()), inp("offset", "Vec3", vecPin(0, 0, 0))],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.rotate_z", "Rotate Z", "Transform", true,
      "Pure node rotating a geometry around Z through a center point.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("angle_deg", "Float", fv(0)), inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.scale", "Scale", "Transform", true,
      "Pure node scaling a geometry by a per-axis factor around a center point.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("factor", "Vec3", vecPin(1, 1, 1)), inp("center", "Vec3", vecPin(0, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.twist", "Twist", "Transform", true,
      "Pure node twisting a geometry progressively along its height.",
      [inp("geometry", "Geometry", emptyGeometryPin()), inp("angle_deg", "Float", fv(0))],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.linear_array", "Linear Array", "Transform", true,
      "Pure node repeating a geometry along a step vector.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("count", "Int", iv(3)), inp("step", "Vec3", vecPin(3, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.polar_array", "Polar Array", "Transform", true,
      "Pure node repeating a geometry around Z through a center point.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("count", "Int", iv(8)), inp("center", "Vec3", vecPin(0, 0, 0)),
        inp("total_angle_deg", "Float", fv(360)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.mirror", "Mirror", "Transform", true,
      "Pure node mirroring a geometry across a plane through an origin with a normal.",
      [
        inp("geometry", "Geometry", emptyGeometryPin()),
        inp("origin", "Vec3", vecPin(0, 0, 0)), inp("normal", "Vec3", vecPin(1, 0, 0)),
      ],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "transform.merge", "Merge", "Transform", true,
      "Pure node merging two geometries into one.",
      [inp("a", "Geometry", emptyGeometryPin()), inp("b", "Geometry", emptyGeometryPin())],
      [outp("geometry", "Geometry", emptyGeometryPin())],
    ),
    spec(
      "output.viewport", "Viewport Output", "Output", false,
      "Executes: sends a geometry to the 3D viewport with a name, layer and RGB color.",
      [
        inp("exec", "Exec"), inp("geometry", "Geometry", emptyGeometryPin()),
        inp("name", "String", sv("")), inp("layer", "String", sv("")),
        inp("r", "Int", iv(0)), inp("g", "Int", iv(0)), inp("b", "Int", iv(0)),
      ],
      [outp("exec", "Exec")],
    ),
    spec(
      "output.curve_preview", "Curve Preview", "Output", false,
      "Executes: sends a curve to the viewport as a preview line.",
      [inp("exec", "Exec"), inp("curve", "Curve", emptyCurvePin())],
      [outp("exec", "Exec")],
    ),
    spec(
      "output.export_step", "Export STEP", "Output", false,
      "Executes: records a STEP export path in the evaluation result.",
      [inp("exec", "Exec"), inp("path", "String", sv(""))],
      [outp("exec", "Exec")],
    ),
    spec(
      "freecad.sync", "FreeCAD Sync", "FreeCAD", false,
      "Executes: requests a live sync of the built geometry to FreeCAD.",
      [inp("exec", "Exec"), inp("enabled", "Bool", bv(true))],
      [outp("exec", "Exec")],
    ),
  ];
}

/* ===================================================================== */
/* Browser presets — mirror `openrhino-blueprint::preset_blueprints()`   */
/* ===================================================================== */

function presetNode(
  id: string,
  kind: string,
  position: [number, number],
  label: string | null,
  params: Record<string, PinValue>,
): NodeInstance {
  return { id, kind, position, params, label };
}

function presetWire(id: string, fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  return { id, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}

function presetGraph(
  name: string,
  description: string,
  nodes: NodeInstance[],
  wires: Wire[],
): BlueprintGraph {
  return { version: "1.0", name, description, nodes, wires };
}

function buildPresets(): BlueprintGraph[] {
  const tower = presetGraph(
    "Twisted Parametric Tower",
    "Parametric twisted loft tower with a structural core and plinth, synced to FreeCAD.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("tower_height", "input.float_slider", [260, 320], "TowerHeight", {
        value: fv(48), min: fv(5), max: fv(80),
      }),
      presetNode("twist_deg", "input.float_slider", [260, 460], "TwistDeg", {
        value: fv(115), min: fv(0), max: fv(270),
      }),
      presetNode("floors", "input.int_slider", [260, 600], "Floors", {
        value: iv(16), min: iv(2), max: iv(40),
      }),
      presetNode("sides", "input.int_slider", [260, 740], "Sides", {
        value: iv(6), min: iv(3), max: iv(16),
      }),
      presetNode("base_radius", "input.float_slider", [260, 880], "BaseRadius", {
        value: fv(10), min: fv(2), max: fv(25),
      }),
      presetNode("taper", "input.float_slider", [260, 1020], "Taper", {
        value: fv(0.65), min: fv(0.1), max: fv(1),
      }),
      presetNode("tower", "solid.loft_tower", [560, 300], null, {}),
      presetNode("vp_tower", "output.viewport", [860, 220], "TowerFacade", {
        name: sv("TowerFacade"), layer: sv("Architecture"), r: iv(140), g: iv(165), b: iv(195),
      }),
      presetNode("core", "solid.cylinder", [560, 560], null, {
        radius: fv(4.5), segments: iv(24), base: vecPin(0, 0, 0),
      }),
      presetNode("vp_core", "output.viewport", [860, 520], "StructuralCore", {
        name: sv("StructuralCore"), layer: sv("Structure"), r: iv(70), g: iv(75), b: iv(85),
      }),
      presetNode("plinth", "solid.box", [560, 780], null, {
        width: fv(26), depth: fv(26), height: fv(2), center: vecPin(0, 0, 1),
      }),
      presetNode("vp_plinth", "output.viewport", [860, 760], "Plinth", {
        name: sv("Plinth"), layer: sv("Architecture"), r: iv(160), g: iv(160), b: iv(155),
      }),
      presetNode("freecad_sync", "freecad.sync", [1120, 760], null, { enabled: bv(true) }),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_tower", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_core", "exec"),
      presetWire("w4", "sequence", "then_2", "vp_plinth", "exec"),
      presetWire("w5", "vp_plinth", "exec", "freecad_sync", "exec"),
      presetWire("w6", "tower_height", "value", "tower", "height"),
      presetWire("w7", "twist_deg", "value", "tower", "twist_deg"),
      presetWire("w8", "floors", "value", "tower", "floors"),
      presetWire("w9", "sides", "value", "tower", "sides"),
      presetWire("w10", "base_radius", "value", "tower", "radius"),
      presetWire("w11", "taper", "value", "tower", "taper"),
      presetWire("w12", "tower_height", "value", "core", "height"),
      presetWire("w13", "tower", "geometry", "vp_tower", "geometry"),
      presetWire("w14", "core", "geometry", "vp_core", "geometry"),
      presetWire("w15", "plinth", "geometry", "vp_plinth", "geometry"),
    ],
  );

  const pavilion = presetGraph(
    "Ribbed Parametric Pavilion",
    "Wavy NURBS ribs arrayed over a stone deck, with a curve preview.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("rib_curve", "curve.nurbs_wave", [560, 240], null, {
        span: fv(18), height: fv(6), amplitude: fv(0.6), samples: iv(64),
      }),
      presetNode("rib_pipe", "solid.pipe", [840, 240], null, {
        radius: fv(0.18), segments: iv(12),
      }),
      presetNode("rib_array", "transform.linear_array", [1120, 240], null, {
        count: iv(9), step: vecPin(0, 1.8, 0),
      }),
      presetNode("vp_ribs", "output.viewport", [1400, 240], "TimberRibs", {
        name: sv("TimberRibs"), layer: sv("Architecture"), r: iv(176), g: iv(110), b: iv(66),
      }),
      presetNode("deck", "solid.box", [560, 520], null, {
        width: fv(20), depth: fv(16), height: fv(0.5), center: vecPin(0, 7.2, -0.25),
      }),
      presetNode("vp_deck", "output.viewport", [860, 520], "Deck", {
        name: sv("Deck"), layer: sv("Architecture"), r: iv(140), g: iv(135), b: iv(125),
      }),
      presetNode("vp_preview", "output.curve_preview", [560, 760], null, {}),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_ribs", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_deck", "exec"),
      presetWire("w4", "sequence", "then_2", "vp_preview", "exec"),
      presetWire("w5", "rib_curve", "curve", "rib_pipe", "curve"),
      presetWire("w6", "rib_pipe", "geometry", "rib_array", "geometry"),
      presetWire("w7", "rib_array", "geometry", "vp_ribs", "geometry"),
      presetWire("w8", "deck", "geometry", "vp_deck", "geometry"),
      presetWire("w9", "rib_curve", "curve", "vp_preview", "curve"),
    ],
  );

  const flange = presetGraph(
    "Mechanical Flange (FreeCAD Ready)",
    "Flange body with a polar bolt pattern, ready to sync to FreeCAD.",
    [
      presetNode("event", "event.on_build", [0, 120], null, {}),
      presetNode("sequence", "flow.sequence", [260, 120], null, {}),
      presetNode("flange", "solid.cylinder", [560, 220], null, {
        radius: fv(5), height: fv(1.2), segments: iv(48), base: vecPin(0, 0, 0),
      }),
      presetNode("hub", "solid.cylinder", [560, 420], null, {
        radius: fv(2), height: fv(1.8), segments: iv(32), base: vecPin(0, 0, 1.2),
      }),
      presetNode("merge_body", "transform.merge", [840, 300], null, {}),
      presetNode("vp_body", "output.viewport", [1120, 300], "FlangeBody", {
        name: sv("FlangeBody"), layer: sv("Mechanical"), r: iv(170), g: iv(175), b: iv(180),
      }),
      presetNode("bolt", "solid.cylinder", [560, 640], null, {
        radius: fv(0.35), height: fv(0.9), segments: iv(16), base: vecPin(0, 0, 0),
      }),
      presetNode("bolt_move", "transform.move", [840, 640], null, {
        offset: vecPin(3.8, 0, 1.2),
      }),
      presetNode("bolt_array", "transform.polar_array", [1120, 640], null, {
        count: iv(8), center: vecPin(0, 0, 0), total_angle_deg: fv(360),
      }),
      presetNode("vp_bolts", "output.viewport", [1400, 640], "BoltPattern", {
        name: sv("BoltPattern"), layer: sv("Mechanical"), r: iv(185), g: iv(150), b: iv(70),
      }),
      presetNode("freecad_sync", "freecad.sync", [1660, 640], null, { enabled: bv(true) }),
    ],
    [
      presetWire("w1", "event", "exec", "sequence", "exec"),
      presetWire("w2", "sequence", "then_0", "vp_body", "exec"),
      presetWire("w3", "sequence", "then_1", "vp_bolts", "exec"),
      presetWire("w4", "vp_bolts", "exec", "freecad_sync", "exec"),
      presetWire("w5", "flange", "geometry", "merge_body", "a"),
      presetWire("w6", "hub", "geometry", "merge_body", "b"),
      presetWire("w7", "merge_body", "geometry", "vp_body", "geometry"),
      presetWire("w8", "bolt", "geometry", "bolt_move", "geometry"),
      presetWire("w9", "bolt_move", "geometry", "bolt_array", "geometry"),
      presetWire("w10", "bolt_array", "geometry", "vp_bolts", "geometry"),
    ],
  );
  return [tower, pavilion, flange];
}

/* ===================================================================== */
/* Vector helpers (tuples internally, Vec3 objects at the boundary)       */
/* ===================================================================== */

type Pt = [number, number, number];

const toPt = (v: Vec3): Pt => [v.x, v.y, v.z];
const toVec3 = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
const copyPt = (p: Pt): Pt => [p[0], p[1], p[2]];
const addPt = (a: Pt, b: Pt): Pt => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const subPt = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scalePt = (a: Pt, s: number): Pt => [a[0] * s, a[1] * s, a[2] * s];
const dotPt = (a: Pt, b: Pt): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const crossPt = (a: Pt, b: Pt): Pt => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
function lengthPt(a: Pt): number {
  return Math.hypot(a[0], a[1], a[2]);
}
function normalizePt(a: Pt, fallback: Pt = [0, 0, 1]): Pt {
  const len = lengthPt(a);
  if (!Number.isFinite(len) || len < 1e-12) return copyPt(fallback);
  return [a[0] / len, a[1] / len, a[2] / len];
}
function centroidPt(points: Pt[]): Pt {
  if (points.length === 0) return [0, 0, 0];
  const sum = points.reduce<Pt>((acc, p) => addPt(acc, p), [0, 0, 0]);
  return scalePt(sum, 1 / points.length);
}
function rotateZPt(p: Pt, center: Pt, angleRad: number): Pt {
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const dx = p[0] - center[0];
  const dy = p[1] - center[1];
  return [center[0] + dx * cos - dy * sin, center[1] + dx * sin + dy * cos, p[2]];
}
function rotateZVector(p: Pt, angleRad: number): Pt {
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  return [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]];
}

function planeFromOriginNormal(origin: Vec3, normal: Vec3): Plane {
  const n = normalizePt(toPt(normal), [0, 0, 1]);
  const helper: Pt = Math.abs(n[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  const xAxis = normalizePt(crossPt(helper, n), [1, 0, 0]);
  const yAxis = normalizePt(crossPt(n, xAxis), [0, 1, 0]);
  return {
    origin: { ...origin },
    x_axis: toVec3(xAxis),
    y_axis: toVec3(yAxis),
    normal: toVec3(n),
  };
}

/* ===================================================================== */
/* Mesh building primitives (flat-shaded triangle soup, indexed)          */
/* ===================================================================== */

function addEdge(mesh: TriMeshData, a: Pt, b: Pt): void {
  mesh.edges.push(copyPt(a), copyPt(b));
}

function addTri(mesh: TriMeshData, a: Pt, b: Pt, c: Pt): void {
  const normal = crossPt(subPt(b, a), subPt(c, a));
  if (lengthPt(normal) < 1e-12 || !normal.every(Number.isFinite)) return;
  const unit = normalizePt(normal, [0, 0, 1]);
  const base = mesh.positions.length;
  mesh.positions.push(copyPt(a), copyPt(b), copyPt(c));
  mesh.normals.push(copyPt(unit), copyPt(unit), copyPt(unit));
  mesh.indices.push(base, base + 1, base + 2);
}

/** Add a triangle flipped (if needed) so its normal points away from `reference`. */
function addTriOriented(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, reference: Pt): void {
  const normal = crossPt(subPt(b, a), subPt(c, a));
  const centroid = scalePt(addPt(addPt(a, b), c), 1 / 3);
  if (dotPt(normal, subPt(centroid, reference)) < 0) {
    addTri(mesh, a, c, b);
  } else {
    addTri(mesh, a, b, c);
  }
}

function addQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt): void {
  addTri(mesh, a, b, c);
  addTri(mesh, a, c, d);
}

function addQuadOriented(
  mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt, reference: Pt,
): void {
  addTriOriented(mesh, a, b, c, reference);
  addTriOriented(mesh, a, c, d, reference);
}

function cloneMesh(mesh: TriMeshData): TriMeshData {
  return {
    id: mesh.id,
    name: mesh.name,
    layer: mesh.layer,
    color: [mesh.color[0], mesh.color[1], mesh.color[2]],
    positions: mesh.positions.map(copyPt),
    normals: mesh.normals.map(copyPt),
    indices: [...mesh.indices],
    edges: mesh.edges.map(copyPt),
  };
}

function cloneCurve(curve: CurveData): CurveData {
  return {
    points: curve.points.map((p) => ({ x: p.x, y: p.y, z: p.z })),
    closed: curve.closed,
    kind: curve.kind,
  };
}

function mergeMeshes(meshes: TriMeshData[], name?: string): TriMeshData {
  const result = emptyMeshData(name ?? "");
  for (const mesh of meshes) {
    const offset = result.positions.length;
    result.positions.push(...mesh.positions.map(copyPt));
    result.normals.push(...mesh.normals.map(copyPt));
    result.indices.push(...mesh.indices.map((i) => i + offset));
    result.edges.push(...mesh.edges.map(copyPt));
    if (!result.name && mesh.name) result.name = mesh.name;
    if (result.layer === "Default" && mesh.layer !== "Default") result.layer = mesh.layer;
  }
  if (name !== undefined) result.name = name;
  return result;
}

/* ---------- solid generators ---------- */

function makeBox(width: number, depth: number, height: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const x0 = center.x - width / 2;
  const x1 = center.x + width / 2;
  const y0 = center.y - depth / 2;
  const y1 = center.y + depth / 2;
  const z0 = center.z - height / 2;
  const z1 = center.z + height / 2;
  const c: Pt[] = [
    [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
    [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
  ];
  // Bottom (-Z), top (+Z)
  addTri(mesh, c[0], c[2], c[1]);
  addTri(mesh, c[0], c[3], c[2]);
  addTri(mesh, c[4], c[5], c[6]);
  addTri(mesh, c[4], c[6], c[7]);
  // Front (-Y), back (+Y)
  addTri(mesh, c[0], c[1], c[5]);
  addTri(mesh, c[0], c[5], c[4]);
  addTri(mesh, c[2], c[3], c[7]);
  addTri(mesh, c[2], c[7], c[6]);
  // Left (-X), right (+X)
  addTri(mesh, c[3], c[0], c[4]);
  addTri(mesh, c[3], c[4], c[7]);
  addTri(mesh, c[1], c[2], c[6]);
  addTri(mesh, c[1], c[6], c[5]);
  const edgePairs: [number, number][] = [
    [0, 1], [1, 2], [2, 3], [3, 0],
    [4, 5], [5, 6], [6, 7], [7, 4],
    [0, 4], [1, 5], [2, 6], [3, 7],
  ];
  edgePairs.forEach(([a, b]) => addEdge(mesh, c[a], c[b]));
  return mesh;
}

function ringPointXZ(center: Vec3, radius: number, angleRad: number, z: number): Pt {
  return [center.x + radius * Math.cos(angleRad), center.y + radius * Math.sin(angleRad), z];
}

function makeCylinder(
  radius: number, height: number, segments: number, base: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("");
  const seg = Math.max(3, segments);
  const bottom: Pt[] = [];
  const top: Pt[] = [];
  for (let i = 0; i < seg; i += 1) {
    const angle = (i / seg) * Math.PI * 2;
    bottom.push(ringPointXZ(base, radius, angle, base.z));
    top.push(ringPointXZ(base, radius, angle, base.z + height));
  }
  const bottomCenter: Pt = [base.x, base.y, base.z];
  const topCenter: Pt = [base.x, base.y, base.z + height];
  for (let i = 0; i < seg; i += 1) {
    const next = (i + 1) % seg;
    addQuad(mesh, bottom[i], bottom[next], top[next], top[i]);
    addTri(mesh, topCenter, top[i], top[next]);
    addTri(mesh, bottomCenter, bottom[next], bottom[i]);
    addEdge(mesh, bottom[i], bottom[next]);
    addEdge(mesh, top[i], top[next]);
    addEdge(mesh, bottom[i], top[i]);
  }
  return mesh;
}

function makeSphere(radius: number, uSegments: number, vSegments: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const centerPt = toPt(center);
  const pointAt = (iy: number, iu: number): Pt => {
    const phi = (iy / vSegments) * Math.PI;
    const theta = (iu / uSegments) * Math.PI * 2;
    return [
      center.x + radius * Math.sin(phi) * Math.cos(theta),
      center.y + radius * Math.sin(phi) * Math.sin(theta),
      center.z + radius * Math.cos(phi),
    ];
  };
  const topPole = pointAt(0, 0);
  const bottomPole = pointAt(vSegments, 0);
  const rings: Pt[][] = [];
  for (let iy = 1; iy < vSegments; iy += 1) {
    const ring: Pt[] = [];
    for (let iu = 0; iu < uSegments; iu += 1) ring.push(pointAt(iy, iu));
    rings.push(ring);
  }
  if (rings.length > 0) {
    const first = rings[0];
    const last = rings[rings.length - 1];
    for (let iu = 0; iu < uSegments; iu += 1) {
      const next = (iu + 1) % uSegments;
      addTriOriented(mesh, topPole, first[iu], first[next], centerPt);
      addTriOriented(mesh, bottomPole, last[next], last[iu], centerPt);
      addEdge(mesh, topPole, first[iu]);
      addEdge(mesh, last[iu], bottomPole);
    }
    rings.forEach((ring) => {
      for (let iu = 0; iu < uSegments; iu += 1) {
        addEdge(mesh, ring[iu], ring[(iu + 1) % uSegments]);
      }
    });
    for (let r = 0; r + 1 < rings.length; r += 1) {
      for (let iu = 0; iu < uSegments; iu += 1) {
        const next = (iu + 1) % uSegments;
        addQuadOriented(
          mesh,
          rings[r][iu], rings[r][next], rings[r + 1][next], rings[r + 1][iu],
          centerPt,
        );
        addEdge(mesh, rings[r][iu], rings[r + 1][iu]);
      }
    }
  }
  return mesh;
}

function makeCone(radius: number, height: number, segments: number, base: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const seg = Math.max(3, segments);
  const basePts: Pt[] = [];
  for (let i = 0; i < seg; i += 1) {
    const angle = (i / seg) * Math.PI * 2;
    basePts.push(ringPointXZ(base, radius, angle, base.z));
  }
  const apex: Pt = [base.x, base.y, base.z + height];
  const baseCenter: Pt = [base.x, base.y, base.z];
  const ref: Pt = [base.x, base.y, base.z + height / 2];
  for (let i = 0; i < seg; i += 1) {
    const next = (i + 1) % seg;
    addTriOriented(mesh, basePts[i], basePts[next], apex, ref);
    addTriOriented(mesh, baseCenter, basePts[next], basePts[i], ref);
    addEdge(mesh, basePts[i], basePts[next]);
    addEdge(mesh, basePts[i], apex);
  }
  return mesh;
}

function makeTorus(
  majorRadius: number, minorRadius: number, uSegments: number, vSegments: number, center: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("");
  const u = Math.max(3, uSegments);
  const v = Math.max(3, vSegments);
  const pointAt = (iu: number, ivv: number): Pt => {
    const uu = (iu / u) * Math.PI * 2;
    const vv = (ivv / v) * Math.PI * 2;
    const ringR = majorRadius + minorRadius * Math.cos(vv);
    return [
      center.x + ringR * Math.cos(uu),
      center.y + ringR * Math.sin(uu),
      center.z + minorRadius * Math.sin(vv),
    ];
  };
  const tubeCenterAt = (iu: number): Pt => {
    const uu = (iu / u) * Math.PI * 2;
    return [center.x + majorRadius * Math.cos(uu), center.y + majorRadius * Math.sin(uu), center.z];
  };
  for (let i = 0; i < u; i += 1) {
    const nextU = i + 1;
    for (let j = 0; j < v; j += 1) {
      const nextV = j + 1;
      addQuadOriented(
        mesh,
        pointAt(i, j), pointAt(nextU, j), pointAt(nextU, nextV), pointAt(i, nextV),
        tubeCenterAt(i),
      );
    }
    for (let j = 0; j < v; j += 1) {
      addEdge(mesh, pointAt(i, j), pointAt(i, j + 1));
    }
    addEdge(mesh, pointAt(i, 0), pointAt(nextU, 0));
    addEdge(mesh, pointAt(i, Math.floor(v / 2)), pointAt(nextU, Math.floor(v / 2)));
  }
  return mesh;
}

function makePlaneSurface(width: number, depth: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const hw = width / 2;
  const hd = depth / 2;
  const c: Pt[] = [
    [center.x - hw, center.y - hd, center.z],
    [center.x + hw, center.y - hd, center.z],
    [center.x + hw, center.y + hd, center.z],
    [center.x - hw, center.y + hd, center.z],
  ];
  addQuad(mesh, c[0], c[1], c[2], c[3]);
  for (let i = 0; i < 4; i += 1) addEdge(mesh, c[i], c[(i + 1) % 4]);
  return mesh;
}

function extrudeCurveMesh(curve: CurveData, direction: Vec3, cap: boolean): TriMeshData {
  const mesh = emptyMeshData("");
  const pts = curve.points.map(toPt);
  if (pts.length < 2) return mesh;
  const dir = toPt(direction);
  const top = pts.map((p) => addPt(p, dir));
  const segmentCount = curve.closed ? pts.length : pts.length - 1;
  for (let i = 0; i < segmentCount; i += 1) {
    const next = curve.closed ? (i + 1) % pts.length : i + 1;
    addQuad(mesh, pts[i], pts[next], top[next], top[i]);
    addEdge(mesh, pts[i], pts[next]);
    addEdge(mesh, top[i], top[next]);
    addEdge(mesh, pts[i], top[i]);
  }
  if (cap && curve.closed && pts.length >= 3) {
    const bottomCenter = centroidPt(pts);
    const topCenter = addPt(bottomCenter, dir);
    const materialCenter = addPt(bottomCenter, scalePt(dir, 0.5));
    for (let i = 0; i < pts.length; i += 1) {
      const next = (i + 1) % pts.length;
      addTriOriented(mesh, bottomCenter, pts[i], pts[next], materialCenter);
      addTriOriented(mesh, topCenter, top[i], top[next], materialCenter);
    }
  }
  return mesh;
}

function revolveCurveMesh(curve: CurveData, angleDeg: number, segments: number): TriMeshData {
  const mesh = emptyMeshData("");
  const profile = curve.points.map(toPt);
  if (profile.length < 2) return mesh;
  const seg = Math.max(3, segments);
  const fullTurn = angleDeg >= 360 - 1e-9;
  const ringCount = fullTurn ? seg : seg + 1;
  const rings: Pt[][] = [];
  for (let i = 0; i < ringCount; i += 1) {
    const angle = ((fullTurn ? i / seg : i / seg) * angleDeg * Math.PI) / 180;
    rings.push(profile.map((p) => rotateZPt(p, [0, 0, p[2]], angle)));
  }
  for (let i = 0; i < rings.length; i += 1) {
    const nextIndex = fullTurn ? (i + 1) % seg : i + 1;
    if (!fullTurn && nextIndex >= rings.length) break;
    for (let j = 0; j + 1 < profile.length; j += 1) {
      const ref: Pt = [0, 0, (profile[j][2] + profile[j + 1][2]) / 2];
      addQuadOriented(
        mesh,
        rings[i][j], rings[nextIndex][j], rings[nextIndex][j + 1], rings[i][j + 1],
        ref,
      );
      addEdge(mesh, rings[i][j], rings[i][j + 1]);
    }
    for (let j = 0; j + 1 < profile.length; j += 1) {
      addEdge(mesh, rings[i][j], rings[nextIndex][j]);
    }
  }
  return mesh;
}

function pipeCurveMesh(curve: CurveData, radius: number, radialSegments: number): TriMeshData {
  const mesh = emptyMeshData("");
  const pts = curve.points.map(toPt);
  if (pts.length < 2) return mesh;
  const seg = Math.max(3, radialSegments);
  const tangentAt = (i: number): Pt => {
    const prev = pts[Math.max(0, i - 1)];
    const next = pts[Math.min(pts.length - 1, i + 1)];
    return normalizePt(subPt(next, prev), [1, 0, 0]);
  };
  const rings: Pt[][] = pts.map((point, i) => {
    const tangent = tangentAt(i);
    const up: Pt = Math.abs(tangent[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
    const e1 = normalizePt(crossPt(tangent, up), [1, 0, 0]);
    const e2 = normalizePt(crossPt(tangent, e1), [0, 1, 0]);
    const ring: Pt[] = [];
    for (let k = 0; k < seg; k += 1) {
      const angle = (k / seg) * Math.PI * 2;
      const offset = addPt(scalePt(e1, Math.cos(angle) * radius), scalePt(e2, Math.sin(angle) * radius));
      ring.push(addPt(point, offset));
    }
    return ring;
  });
  for (let i = 0; i + 1 < rings.length; i += 1) {
    const ref = scalePt(addPt(pts[i], pts[i + 1]), 0.5);
    for (let k = 0; k < seg; k += 1) {
      const next = (k + 1) % seg;
      addQuadOriented(mesh, rings[i][k], rings[i][next], rings[i + 1][next], rings[i + 1][k], ref);
    }
    for (let k = 0; k < seg; k += 1) {
      addEdge(mesh, rings[i][k], rings[i + 1][k]);
    }
  }
  const firstCenter = pts[0];
  const lastCenter = pts[pts.length - 1];
  const curveCenter = centroidPt(pts);
  for (let k = 0; k < seg; k += 1) {
    const next = (k + 1) % seg;
    addTriOriented(mesh, firstCenter, rings[0][next], rings[0][k], curveCenter);
    const last = rings.length - 1;
    addTriOriented(mesh, lastCenter, rings[last][k], rings[last][next], curveCenter);
    addEdge(mesh, rings[0][k], rings[0][next]);
    addEdge(mesh, rings[last][k], rings[last][next]);
  }
  return mesh;
}

function loftTower(
  radius: number, sides: number, height: number, floors: number, twistDeg: number, taper: number,
): { mesh: TriMeshData; curves: CurveData[] } {
  const mesh = emptyMeshData("");
  const curves: CurveData[] = [];
  const levels: Pt[][] = [];
  for (let level = 0; level <= floors; level += 1) {
    const t = floors === 0 ? 0 : level / floors;
    const levelRadius = Math.max(0.001, radius * (1 + (taper - 1) * t));
    const angleOffset = (twistDeg * t * Math.PI) / 180;
    const ring: Pt[] = [];
    const points: Vec3[] = [];
    for (let s = 0; s < sides; s += 1) {
      const angle = angleOffset + (s / sides) * Math.PI * 2;
      const point: Pt = [
        levelRadius * Math.cos(angle),
        levelRadius * Math.sin(angle),
        height * t,
      ];
      ring.push(point);
      points.push(toVec3(point));
    }
    levels.push(ring);
    curves.push({ points, closed: true, kind: "Polygon" });
  }
  const materialCenter: Pt = [0, 0, height / 2];
  for (let level = 0; level + 1 < levels.length; level += 1) {
    const zRef = (levels[level][0][2] + levels[level + 1][0][2]) / 2;
    for (let s = 0; s < sides; s += 1) {
      const next = (s + 1) % sides;
      addQuadOriented(
        mesh,
        levels[level][s], levels[level][next], levels[level + 1][next], levels[level + 1][s],
        [0, 0, zRef],
      );
      addEdge(mesh, levels[level][s], levels[level][next]);
      addEdge(mesh, levels[level][s], levels[level + 1][s]);
    }
  }
  if (levels.length > 0) {
    const bottomCenter: Pt = [0, 0, 0];
    const topCenter: Pt = [0, 0, height];
    const lastLevel = levels[levels.length - 1];
    for (let s = 0; s < sides; s += 1) {
      const next = (s + 1) % sides;
      addTriOriented(mesh, bottomCenter, levels[0][s], levels[0][next], materialCenter);
      addTriOriented(mesh, topCenter, lastLevel[s], lastLevel[next], materialCenter);
      addEdge(mesh, lastLevel[s], lastLevel[next]);
    }
  }
  return { mesh, curves };
}

/* ---------- curve generators ---------- */

function circlePoints(center: Vec3, radius: number, segments: number): Vec3[] {
  const points: Vec3[] = [];
  for (let i = 0; i < segments; i += 1) {
    const angle = (i / segments) * Math.PI * 2;
    points.push({
      x: center.x + radius * Math.cos(angle),
      y: center.y + radius * Math.sin(angle),
      z: center.z,
    });
  }
  return points;
}

function nurbsWaveCurve(span: number, height: number, amplitude: number, samples: number): CurveData {
  const controls: Pt[] = [];
  for (let step = 0; step <= 8; step += 1) {
    const t = step / 8;
    const x = -span / 2 + span * t;
    const arch = height * Math.sin(Math.PI * t);
    const wave = amplitude * Math.sin(2 * Math.PI * t) * Math.sin(Math.PI * t);
    controls.push([x, 0, arch + wave]);
  }
  const padded: Pt[] = [
    subPt(scalePt(controls[0], 2), controls[1]),
    ...controls,
    subPt(scalePt(controls[controls.length - 1], 2), controls[controls.length - 2]),
  ];
  const count = Math.max(2, samples);
  const points: Vec3[] = [];
  for (let s = 0; s < count; s += 1) {
    const u = s / (count - 1);
    const scaled = u * (controls.length - 1);
    const segIndex = Math.min(controls.length - 2, Math.floor(scaled));
    const t = scaled - segIndex;
    const p0 = padded[segIndex];
    const p1 = padded[segIndex + 1];
    const p2 = padded[segIndex + 2];
    const p3 = padded[segIndex + 3];
    const t2 = t * t;
    const t3 = t2 * t;
    const point: Pt = [0, 1, 2].map((axis) => {
      const a = p0[axis];
      const b = p1[axis];
      const c = p2[axis];
      const d = p3[axis];
      return 0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
    }) as Pt;
    points.push(toVec3(point));
  }
  return { points, closed: false, kind: "Nurbs" };
}

/* ---------- transforms (return fresh meshes) ---------- */

function translateMesh(mesh: TriMeshData, offset: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const o = toPt(offset);
  result.positions = result.positions.map((p) => addPt(p, o));
  result.edges = result.edges.map((p) => addPt(p, o));
  return result;
}

function rotateZMesh(mesh: TriMeshData, angleDeg: number, center: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const angle = (angleDeg * Math.PI) / 180;
  const c = toPt(center);
  result.positions = result.positions.map((p) => rotateZPt(p, c, angle));
  result.normals = result.normals.map((p) => rotateZVector(p, angle));
  result.edges = result.edges.map((p) => rotateZPt(p, c, angle));
  return result;
}

function scaleMesh(mesh: TriMeshData, factor: Vec3, center: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const c = toPt(center);
  const f = toPt(factor);
  result.positions = result.positions.map((p) => [
    c[0] + (p[0] - c[0]) * f[0],
    c[1] + (p[1] - c[1]) * f[1],
    c[2] + (p[2] - c[2]) * f[2],
  ]);
  result.normals = result.normals.map((n) =>
    normalizePt(
      [
        f[0] !== 0 ? n[0] / f[0] : 0,
        f[1] !== 0 ? n[1] / f[1] : 0,
        f[2] !== 0 ? n[2] / f[2] : 0,
      ],
      [0, 0, 1],
    ),
  );
  result.edges = result.edges.map((p) => [
    c[0] + (p[0] - c[0]) * f[0],
    c[1] + (p[1] - c[1]) * f[1],
    c[2] + (p[2] - c[2]) * f[2],
  ]);
  return result;
}

function twistMesh(mesh: TriMeshData, totalAngleDeg: number): TriMeshData {
  const result = cloneMesh(mesh);
  if (result.positions.length === 0) return result;
  let zMin = Infinity;
  let zMax = -Infinity;
  result.positions.forEach((p) => {
    zMin = Math.min(zMin, p[2]);
    zMax = Math.max(zMax, p[2]);
  });
  const range = zMax - zMin;
  if (range < 1e-12 || !Number.isFinite(range)) return result;
  const angles = result.positions.map(
    (p) => ((p[2] - zMin) / range) * totalAngleDeg * (Math.PI / 180),
  );
  result.positions = result.positions.map((p, i) => rotateZPt(p, [0, 0, p[2]], angles[i]));
  result.normals = result.normals.map((n, i) => rotateZVector(n, angles[i] ?? 0));
  result.edges = result.edges.map((p) => {
    const t = (p[2] - zMin) / range;
    return rotateZPt(p, [0, 0, p[2]], t * totalAngleDeg * (Math.PI / 180));
  });
  return result;
}

function linearArrayMesh(mesh: TriMeshData, count: number, step: Vec3): TriMeshData {
  const copies: TriMeshData[] = [];
  for (let i = 0; i < count; i += 1) {
    copies.push(
      translateMesh(mesh, { x: step.x * i, y: step.y * i, z: step.z * i }),
    );
  }
  return mergeMeshes(copies, mesh.name || undefined);
}

function polarArrayMesh(
  mesh: TriMeshData, count: number, center: Vec3, totalAngleDeg: number,
): TriMeshData {
  if (count <= 1) return cloneMesh(mesh);
  const fullTurn = Math.abs(totalAngleDeg - 360) < 1e-9;
  const divisor = fullTurn ? count : Math.max(1, count - 1);
  const copies: TriMeshData[] = [];
  for (let i = 0; i < count; i += 1) {
    copies.push(rotateZMesh(mesh, (totalAngleDeg / divisor) * i, center));
  }
  return mergeMeshes(copies, mesh.name || undefined);
}

/* ===================================================================== */
/* Pure local geometry helpers (Rhino commands, browser + Tauri)          */
/* ===================================================================== */

function rotatePointAroundAxis(p: Pt, pivot: Pt, axis: Pt, angleRad: number): Pt {
  const rel = subPt(p, pivot);
  const a = normalizePt(axis, [0, 0, 1]);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term1 = scalePt(rel, cos);
  const term2 = scalePt(crossPt(a, rel), sin);
  const term3 = scalePt(a, dotPt(a, rel) * (1 - cos));
  return addPt(pivot, addPt(addPt(term1, term2), term3));
}

function triangleList(mesh: TriMeshData): [number, number, number][] {
  return meshTriangles(mesh);
}

function recomputeNormals(mesh: TriMeshData): void {
  const tris = triangleList(mesh);
  if (mesh.positions.length === 0) {
    mesh.normals = [];
    return;
  }
  if (mesh.indices.length === 0 && mesh.positions.length % 3 === 0) {
    const normals: Pt[] = [];
    for (let i = 0; i < mesh.positions.length; i += 3) {
      const a = mesh.positions[i] as Pt;
      const b = mesh.positions[i + 1] as Pt;
      const c = mesh.positions[i + 2] as Pt;
      const n = normalizePt(crossPt(subPt(b, a), subPt(c, a)), [0, 0, 1]);
      normals.push(copyPt(n), copyPt(n), copyPt(n));
    }
    mesh.normals = normals;
    return;
  }
  const accum: Pt[] = mesh.positions.map((): Pt => [0, 0, 0]);
  tris.forEach(([a, b, c]) => {
    const pa = mesh.positions[a];
    const pb = mesh.positions[b];
    const pc = mesh.positions[c];
    if (!pa || !pb || !pc) return;
    const n = crossPt(subPt(pb, pa), subPt(pc, pa));
    if (accum[a]) accum[a] = addPt(accum[a] as Pt, n);
    if (accum[b]) accum[b] = addPt(accum[b] as Pt, n);
    if (accum[c]) accum[c] = addPt(accum[c] as Pt, n);
  });
  mesh.normals = accum.map((n) => normalizePt(n, [0, 0, 1]));
}

export interface TransformMeshLocalOptions {
  translate?: [number, number, number];
  rotateDeg?: [number, number, number];
  scale?: [number, number, number];
  pivot?: [number, number, number];
  mirrorNormal?: [number, number, number];
  twistDeg?: number;
}

export function transformMeshLocal(
  mesh: TriMeshData,
  opts: TransformMeshLocalOptions,
): TriMeshData {
  const result = cloneMesh(mesh);
  const pivot: Pt = opts.pivot ? copyPt(opts.pivot) : [0, 0, 0];
  const applyToPoint = (p: Pt): Pt => {
    let q = copyPt(p);
    if (opts.scale) {
      q = [
        pivot[0] + (q[0] - pivot[0]) * opts.scale[0],
        pivot[1] + (q[1] - pivot[1]) * opts.scale[1],
        pivot[2] + (q[2] - pivot[2]) * opts.scale[2],
      ];
    }
    if (opts.mirrorNormal) {
      const n = normalizePt(copyPt(opts.mirrorNormal), [1, 0, 0]);
      const d = dotPt(subPt(q, pivot), n);
      q = subPt(q, scalePt(n, 2 * d));
    }
    // Twist is applied before this via twistPoint (bbox-relative z angle).
    if (opts.rotateDeg) {
      q = rotatePointAroundAxis(q, pivot, [1, 0, 0], (opts.rotateDeg[0] * Math.PI) / 180);
      q = rotatePointAroundAxis(q, pivot, [0, 1, 0], (opts.rotateDeg[1] * Math.PI) / 180);
      q = rotatePointAroundAxis(q, pivot, [0, 0, 1], (opts.rotateDeg[2] * Math.PI) / 180);
    }
    if (opts.translate) q = addPt(q, copyPt(opts.translate));
    return q;
  };
  // Twist needs the pre-transform z range; compute from original positions.
  let zMin = Infinity;
  let zMax = -Infinity;
  mesh.positions.forEach((p) => {
    zMin = Math.min(zMin, p[2]);
    zMax = Math.max(zMax, p[2]);
  });
  const zRange = zMax - zMin;
  const twistPoint = (p: Pt): Pt => {
    if (!opts.twistDeg || !Number.isFinite(zRange) || zRange < 1e-12) return p;
    const t = (p[2] - zMin) / zRange;
    return rotatePointAroundAxis(p, [pivot[0], pivot[1], p[2]], [0, 0, 1], (t * opts.twistDeg * Math.PI) / 180);
  };
  result.positions = result.positions.map((p) => applyToPoint(twistPoint(p)));
  result.edges = result.edges.map((p) => applyToPoint(twistPoint(p)));
  if (opts.mirrorNormal) {
    if (result.indices.length >= 3) {
      for (let i = 0; i + 2 < result.indices.length; i += 3) {
        const tmp = result.indices[i + 1];
        result.indices[i + 1] = result.indices[i + 2] as number;
        result.indices[i + 2] = tmp as number;
      }
    } else {
      for (let i = 0; i + 2 < result.positions.length; i += 3) {
        const tmp = result.positions[i + 1] as Pt;
        result.positions[i + 1] = result.positions[i + 2] as Pt;
        result.positions[i + 2] = tmp;
      }
    }
  }
  recomputeNormals(result);
  return result;
}

export function computeMeshStats(mesh: TriMeshData): {
  vertices: number;
  triangles: number;
  volume: number;
  area: number;
  min: [number, number, number];
  max: [number, number, number];
  center: [number, number, number];
} {
  const tris = triangleList(mesh);
  let volume6 = 0;
  let area = 0;
  tris.forEach(([a, b, c]) => {
    const pa = mesh.positions[a];
    const pb = mesh.positions[b];
    const pc = mesh.positions[c];
    if (!pa || !pb || !pc) return;
    volume6 += dotPt(pa, crossPt(pb, pc));
    area += lengthPt(crossPt(subPt(pb, pa), subPt(pc, pa))) / 2;
  });
  let min: Pt = [0, 0, 0];
  let max: Pt = [0, 0, 0];
  if (mesh.positions.length > 0) {
    min = [Infinity, Infinity, Infinity];
    max = [-Infinity, -Infinity, -Infinity];
    mesh.positions.forEach((p) => {
      for (let axis = 0; axis < 3; axis += 1) {
        const v = p[axis] as number;
        if (v < (min[axis] as number)) min[axis] = v;
        if (v > (max[axis] as number)) max[axis] = v;
      }
    });
  }
  const center: Pt = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
  return {
    vertices: mesh.positions.length,
    triangles: tris.length,
    volume: volume6 / 6,
    area,
    min: copyPt(min),
    max: copyPt(max),
    center: copyPt(center),
  };
}

type OptValue = number | [number, number, number] | string;

function optNumber(opts: Record<string, OptValue>, keys: string[], fallback: number): number {
  for (const key of keys) {
    const v = opts[key];
    if (typeof v === "number" && Number.isFinite(v)) return v;
    if (typeof v === "string" && v.trim() !== "") {
      const parsed = Number.parseFloat(v);
      if (Number.isFinite(parsed)) return parsed;
    }
    if (Array.isArray(v) && typeof v[0] === "number") return v[0];
  }
  return fallback;
}

function optVec(
  opts: Record<string, OptValue>, keys: string[], fallback: Pt,
): Pt {
  for (const key of keys) {
    const v = opts[key];
    if (Array.isArray(v) && v.length >= 3 && v.every((n) => typeof n === "number")) {
      return [v[0] as number, v[1] as number, v[2] as number];
    }
    if (typeof v === "string") {
      const parts = v.split(",").map((s) => Number.parseFloat(s.trim()));
      if (parts.length >= 3 && parts.every(Number.isFinite)) {
        return [parts[0] as number, parts[1] as number, parts[2] as number];
      }
    }
  }
  return copyPt(fallback);
}

function optPoints(opts: Record<string, OptValue>): Pt[] {
  const raw: unknown = opts.points ?? opts.Points;
  if (Array.isArray(raw)) {
    const pts: Pt[] = [];
    raw.forEach((item) => {
      if (Array.isArray(item) && item.length >= 3) {
        pts.push([Number(item[0]), Number(item[1]), Number(item[2])]);
      } else if (typeof item === "string") {
        const parts = item.split(",").map((s) => Number.parseFloat(s));
        if (parts.length >= 3) pts.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    });
    if (pts.length > 0) return pts;
  }
  if (typeof raw === "string") {
    const pts: Pt[] = [];
    raw.split(";").forEach((chunk) => {
      const parts = chunk.split(",").map((s) => Number.parseFloat(s.trim()));
      if (parts.length >= 3 && parts.every(Number.isFinite)) {
        pts.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    });
    if (pts.length > 0) return pts;
  }
  return [];
}

export function createPrimitiveMesh(
  kind: "box" | "cylinder" | "sphere" | "cone" | "torus" | "plane",
  opts: Record<string, number | [number, number, number] | string>,
): TriMeshData {
  const o = opts as Record<string, OptValue>;
  const center = optVec(o, ["center", "Center"], [0, 0, 0]);
  const centerVec: Vec3 = toVec3(center);
  switch (kind) {
    case "box": {
      const mesh = makeBox(
        positiveOr(optNumber(o, ["width", "Width", "x"], 10), 10),
        positiveOr(optNumber(o, ["depth", "Depth", "y"], 10), 10),
        positiveOr(optNumber(o, ["height", "Height", "z"], 10), 10),
        centerVec,
      );
      mesh.name = "Box";
      return mesh;
    }
    case "cylinder": {
      const height = positiveOr(optNumber(o, ["height", "Height"], 10), 10);
      const explicitBase = o.base !== undefined || o.Base !== undefined;
      const basePt = explicitBase
        ? optVec(o, ["base", "Base"], center)
        : [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCylinder(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        height,
        clampInt(Math.round(optNumber(o, ["segments", "Segments"], 32)), 3, 128),
        toVec3(basePt),
      );
      mesh.name = "Cylinder";
      return mesh;
    }
    case "sphere": {
      const u = clampInt(Math.round(optNumber(o, ["segments", "Segments"], 24)), 3, 128);
      const mesh = makeSphere(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        u,
        Math.max(3, Math.floor(u / 2)),
        centerVec,
      );
      mesh.name = "Sphere";
      return mesh;
    }
    case "cone": {
      const height = positiveOr(optNumber(o, ["height", "Height"], 10), 10);
      const basePt = (o.base !== undefined || o.Base !== undefined)
        ? optVec(o, ["base", "Base"], center)
        : [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCone(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        height,
        clampInt(Math.round(optNumber(o, ["segments", "Segments"], 32)), 3, 128),
        toVec3(basePt),
      );
      mesh.name = "Cone";
      return mesh;
    }
    case "torus": {
      const mesh = makeTorus(
        positiveOr(optNumber(o, ["majorRadius", "MajorRadius", "major_radius", "major", "R"], 10), 10),
        positiveOr(optNumber(o, ["minorRadius", "MinorRadius", "minor_radius", "minor", "r"], 3), 3),
        clampInt(Math.round(optNumber(o, ["uSegments", "u_segments", "segments", "Segments"], 32)), 3, 128),
        clampInt(Math.round(optNumber(o, ["vSegments", "v_segments"], 16)), 3, 128),
        centerVec,
      );
      mesh.name = "Torus";
      return mesh;
    }
    case "plane": {
      const mesh = makePlaneSurface(
        positiveOr(optNumber(o, ["width", "Width"], 10), 10),
        positiveOr(optNumber(o, ["depth", "Depth", "height", "Height"], 10), 10),
        centerVec,
      );
      mesh.name = "Plane";
      return mesh;
    }
  }
}

export function createCurvePrimitive(
  kind: "line" | "polyline" | "circle" | "arc" | "rectangle" | "polygon" | "helix" | "nurbs",
  opts: Record<string, number | [number, number, number] | string>,
): CurveData {
  const o = opts as Record<string, OptValue>;
  const center = optVec(o, ["center", "Center"], [0, 0, 0]);
  const centerVec = toVec3(center);
  const segments = clampInt(Math.round(optNumber(o, ["segments", "Segments"], 64)), 3, 512);
  switch (kind) {
    case "line": {
      const from = optVec(o, ["from", "From", "start", "Start"], [0, 0, 0]);
      const to = optVec(o, ["to", "To", "end", "End"], [10, 0, 0]);
      return { points: [toVec3(from), toVec3(to)], closed: false, kind: "Line" };
    }
    case "polyline": {
      const pts = optPoints(o);
      const points = (pts.length >= 2 ? pts : [[0, 0, 0], [10, 0, 0], [10, 10, 0]] as Pt[]).map(toVec3);
      return { points, closed: false, kind: "Polyline" };
    }
    case "circle":
      return {
        points: circlePoints(centerVec, positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5), segments),
        closed: true,
        kind: "Circle",
      };
    case "arc": {
      const radius = positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5);
      const startDeg = optNumber(o, ["startDeg", "start_deg", "StartAngle"], 0);
      const endDeg = optNumber(o, ["endDeg", "end_deg", "Angle"], startDeg + 180);
      const points: Vec3[] = [];
      for (let i = 0; i <= segments; i += 1) {
        const angle = ((startDeg + ((endDeg - startDeg) * i) / segments) * Math.PI) / 180;
        points.push({
          x: center[0] + radius * Math.cos(angle),
          y: center[1] + radius * Math.sin(angle),
          z: center[2],
        });
      }
      return { points, closed: false, kind: "Arc" };
    }
    case "rectangle": {
      const w = positiveOr(optNumber(o, ["width", "Width"], 10), 10) / 2;
      const d = positiveOr(optNumber(o, ["depth", "Depth", "height", "Height"], 10), 10) / 2;
      return {
        points: [
          { x: center[0] - w, y: center[1] - d, z: center[2] },
          { x: center[0] + w, y: center[1] - d, z: center[2] },
          { x: center[0] + w, y: center[1] + d, z: center[2] },
          { x: center[0] - w, y: center[1] + d, z: center[2] },
        ],
        closed: true,
        kind: "Rectangle",
      };
    }
    case "polygon":
      return {
        points: circlePoints(
          centerVec,
          positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
          clampInt(Math.round(optNumber(o, ["sides", "Sides"], 6)), 3, 128),
        ),
        closed: true,
        kind: "Polygon",
      };
    case "helix": {
      const radius = positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5);
      const height = optNumber(o, ["height", "Height"], 20);
      const turns = optNumber(o, ["turns", "Turns"], 3);
      const points: Vec3[] = [];
      for (let i = 0; i <= segments; i += 1) {
        const t = i / segments;
        const angle = t * turns * Math.PI * 2;
        points.push({
          x: center[0] + radius * Math.cos(angle),
          y: center[1] + radius * Math.sin(angle),
          z: center[2] + height * t,
        });
      }
      return { points, closed: false, kind: "Helix" };
    }
    case "nurbs": {
      const curve = nurbsWaveCurve(
        positiveOr(optNumber(o, ["span", "Span", "width", "Width"], 12), 12),
        optNumber(o, ["height", "Height"], 4),
        optNumber(o, ["amplitude", "Amplitude"], 0.5),
        segments,
      );
      if (center[0] === 0 && center[1] === 0 && center[2] === 0) return curve;
      return {
        points: curve.points.map((p) => ({ x: p.x + center[0], y: p.y + center[1], z: p.z + center[2] })),
        closed: curve.closed,
        kind: curve.kind,
      };
    }
  }
}

export function extrudeCurveLocal(curve: CurveData, height: number): TriMeshData {
  const mesh = extrudeCurveMesh(curve, { x: 0, y: 0, z: height }, true);
  mesh.name = "ExtrudeCrv";
  return mesh;
}

export function pipeCurveLocal(curve: CurveData, radius: number): TriMeshData {
  const mesh = pipeCurveMesh(curve, positiveOr(radius, 1), 16);
  mesh.name = "Pipe";
  return mesh;
}

export function arrayMeshLinearLocal(
  mesh: TriMeshData, count: number, step: [number, number, number],
): TriMeshData {
  const result = linearArrayMesh(mesh, clampInt(Math.round(count), 1, 128), {
    x: step[0],
    y: step[1],
    z: step[2],
  });
  result.name = mesh.name;
  return result;
}

export function arrayMeshPolarLocal(
  mesh: TriMeshData,
  count: number,
  center: [number, number, number],
  totalAngleDeg: number,
): TriMeshData {
  const result = polarArrayMesh(mesh, clampInt(Math.round(count), 1, 128), toVec3(center), totalAngleDeg);
  result.name = mesh.name;
  return result;
}

function meshesToStl(meshes: TriMeshData[]): string {
  const lines: string[] = ["solid OpenRhinoRS"];
  meshes.forEach((mesh) => {
    triangleList(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) return;
      const n = normalizePt(crossPt(subPt(pb, pa), subPt(pc, pa)), [0, 0, 0]);
      lines.push(` facet normal ${formatNumber(n[0])} ${formatNumber(n[1])} ${formatNumber(n[2])}`);
      lines.push("  outer loop");
      [pa, pb, pc].forEach((p) => {
        lines.push(`   vertex ${formatNumber(p[0])} ${formatNumber(p[1])} ${formatNumber(p[2])}`);
      });
      lines.push("  endloop");
      lines.push(" endfacet");
    });
  });
  lines.push("endsolid OpenRhinoRS");
  return `${lines.join("\n")}\n`;
}

/* ===================================================================== */
/* Browser graph evaluator (mirrors `openrhino-blueprint` semantics)      */
/* ===================================================================== */

const MAX_EXEC_STEPS = 256;

function pinNumber(value: PinValue | undefined): number {
  if (value && (value.kind === "Float" || value.kind === "Int")) return value.value;
  return 0;
}
function pinBool(value: PinValue | undefined): boolean {
  return value?.kind === "Bool" ? value.value : false;
}
function pinString(value: PinValue | undefined): string {
  return value?.kind === "String" ? value.value : "";
}
function pinVec3(value: PinValue | undefined): Vec3 {
  if (value?.kind === "Vec3") return { x: value.value.x, y: value.value.y, z: value.value.z };
  return { x: 0, y: 0, z: 0 };
}
function pinCurve(value: PinValue | undefined): CurveData {
  if (value?.kind === "Curve") return cloneCurve(value.value);
  if (value?.kind === "CurveList" && value.value.length > 0) return cloneCurve(value.value[0]);
  return emptyCurveData();
}
function pinGeometry(value: PinValue | undefined): TriMeshData {
  if (value?.kind === "Geometry") return value.value;
  if (value?.kind === "GeometryList") return mergeMeshes(value.value);
  return emptyMeshData("");
}

function defaultForPinType(pinType: PinType): PinValue {
  switch (pinType) {
    case "Exec": return { kind: "Exec" };
    case "Float": return fv(0);
    case "Int": return iv(0);
    case "Bool": return bv(false);
    case "String": return sv("");
    case "Vec3": return vecPin(0, 0, 0);
    case "Plane": return {
      kind: "Plane",
      value: {
        origin: { x: 0, y: 0, z: 0 },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    };
    case "Curve": return emptyCurvePin();
    case "Geometry": return emptyGeometryPin();
    case "FloatList": return { kind: "FloatList", value: [] };
    case "CurveList": return { kind: "CurveList", value: [] };
    case "GeometryList": return { kind: "GeometryList", value: [] };
  }
}

class BrowserEvaluator {
  private readonly graph: BlueprintGraph;
  private readonly nodes = new Map<string, NodeInstance>();
  private readonly specs = new Map<string, NodeSpec>();
  private readonly incoming = new Map<string, { fromNode: string; fromPin: string }>();
  private readonly outgoingExec = new Map<string, string[]>();
  private readonly cache = new Map<string, PinValue>();
  private readonly visiting = new Set<string>();
  private readonly diagnostics: EvalDiagnostic[] = [];
  private readonly timings: NodeTiming[] = [];
  private readonly meshes: TriMeshData[] = [];
  private readonly curves: CurveData[] = [];
  private execSteps = 0;
  private execLimitReported = false;
  private freecadSyncRequested = false;
  private stepExportPath: string | null = null;

  constructor(graph: BlueprintGraph) {
    this.graph = graph;
    buildCatalog().forEach((s) => this.specs.set(s.kind, s));
    graph.nodes.forEach((n) => this.nodes.set(n.id, n));
    graph.wires.forEach((wire) => {
      const inKey = `${wire.to_node} ${wire.to_pin}`;
      if (!this.incoming.has(inKey)) {
        this.incoming.set(inKey, { fromNode: wire.from_node, fromPin: wire.from_pin });
      }
      const outKey = `${wire.from_node} ${wire.from_pin}`;
      const targets = this.outgoingExec.get(outKey) ?? [];
      targets.push(wire.to_node);
      this.outgoingExec.set(outKey, targets);
    });
  }

  run(): EvaluationResult {
    const start = performance.now();
    const events = this.graph.nodes
      .filter((n) => n.kind === "event.on_build")
      .map((n) => n.id);
    if (events.length > 0) {
      events.forEach((id) => this.execNode(id));
    } else {
      const viewports = this.graph.nodes
        .filter((n) => n.kind === "output.viewport")
        .map((n) => n.id);
      if (viewports.length > 0) {
        viewports.forEach((id) => this.execNode(id));
      } else {
        this.diagnose(null, "warning", "No 'event.on_build' or 'output.viewport' node found; nothing to execute.");
      }
    }
    return {
      meshes: this.meshes,
      curves: this.curves,
      diagnostics: this.diagnostics,
      timings: this.timings,
      total_duration_ms: performance.now() - start,
      freecad_sync_requested: this.freecadSyncRequested,
      step_export_path: this.stepExportPath,
    };
  }

  private diagnose(nodeId: string | null, severity: string, message: string): void {
    this.diagnostics.push({ node_id: nodeId, severity, message });
  }

  private recordTiming(nodeId: string, startMs: number): void {
    this.timings.push({
      node_id: nodeId,
      duration_us: Math.max(0, Math.round((performance.now() - startMs) * 1000)),
    });
  }

  private specDefault(node: NodeInstance, pinId: string, input: boolean): PinValue {
    const spec = this.specs.get(node.kind);
    const pin = input
      ? spec?.inputs.find((p) => p.id === pinId)
      : spec?.outputs.find((p) => p.id === pinId);
    if (pin?.default_value) return cloneJson(pin.default_value);
    return defaultForPinType(pin?.pin_type ?? "Float");
  }

  private resolveInput(node: NodeInstance, pinId: string): PinValue {
    const wire = this.incoming.get(`${node.id} ${pinId}`);
    if (wire) return this.evaluateOutput(wire.fromNode, wire.fromPin);
    const param = node.params[pinId];
    if (param) return param;
    return this.specDefault(node, pinId, true);
  }

  private num(node: NodeInstance, pinId: string): number {
    return pinNumber(this.resolveInput(node, pinId));
  }
  private int(node: NodeInstance, pinId: string): number {
    return Math.trunc(this.num(node, pinId));
  }
  private bool(node: NodeInstance, pinId: string): boolean {
    return pinBool(this.resolveInput(node, pinId));
  }
  private str(node: NodeInstance, pinId: string): string {
    return pinString(this.resolveInput(node, pinId));
  }
  private vec(node: NodeInstance, pinId: string): Vec3 {
    return pinVec3(this.resolveInput(node, pinId));
  }
  private curve(node: NodeInstance, pinId: string): CurveData {
    return pinCurve(this.resolveInput(node, pinId));
  }
  private geometry(node: NodeInstance, pinId: string): TriMeshData {
    return pinGeometry(this.resolveInput(node, pinId));
  }

  private evaluateOutput(nodeId: string, pinId: string): PinValue {
    const key = `${nodeId} ${pinId}`;
    const cached = this.cache.get(key);
    if (cached) return cached;
    const node = this.nodes.get(nodeId);
    if (!node) {
      this.diagnose(nodeId, "error", `Wire references missing node '${nodeId}'.`);
      return fv(0);
    }
    const specFound = this.specs.get(node.kind);
    if (!specFound) {
      this.diagnose(nodeId, "error", `Unknown node kind '${node.kind}'.`);
      const param = node.params[pinId];
      return param ?? fv(0);
    }
    if (this.visiting.has(nodeId)) {
      this.diagnose(
        nodeId, "error",
        `Cycle detected while evaluating node '${nodeId}' (${node.kind} pin '${pinId}').`,
      );
      return this.specDefault(node, pinId, false);
    }
    this.visiting.add(nodeId);
    const start = performance.now();
    const outputs = this.computeNode(node, specFound);
    this.visiting.delete(nodeId);
    this.recordTiming(nodeId, start);
    Object.entries(outputs).forEach(([outPin, value]) => {
      this.cache.set(`${nodeId} ${outPin}`, value);
    });
    return outputs[pinId] ?? this.specDefault(node, pinId, false);
  }

  private computeNode(node: NodeInstance, specFound: NodeSpec): Record<string, PinValue> {
    switch (node.kind) {
      /* ---- Input ---- */
      case "input.float_slider":
        return { value: fv(this.num(node, "value")) };
      case "input.int_slider":
        return { value: iv(this.int(node, "value")) };
      case "input.bool_toggle":
        return { value: bv(this.bool(node, "value")) };
      case "input.vec3":
        return { vec: vecPin(this.num(node, "x"), this.num(node, "y"), this.num(node, "z")) };
      case "input.plane":
        return {
          plane: {
            kind: "Plane",
            value: planeFromOriginNormal(this.vec(node, "origin"), this.vec(node, "normal")),
          },
        };
      /* ---- Math ---- */
      case "math.add":
        return { result: fv(this.num(node, "a") + this.num(node, "b")) };
      case "math.sub":
        return { result: fv(this.num(node, "a") - this.num(node, "b")) };
      case "math.mul":
        return { result: fv(this.num(node, "a") * this.num(node, "b")) };
      case "math.div": {
        const divisor = this.num(node, "b");
        if (divisor === 0) {
          this.diagnose(node.id, "warning", "math.div: division by zero, returning 0.");
          return { result: fv(0) };
        }
        return { result: fv(this.num(node, "a") / divisor) };
      }
      case "math.remap": {
        const inMin = this.num(node, "in_min");
        const inMax = this.num(node, "in_max");
        const outMin = this.num(node, "out_min");
        const outMax = this.num(node, "out_max");
        const range = inMax - inMin;
        const result = range === 0 ? outMin : outMin + ((this.num(node, "value") - inMin) / range) * (outMax - outMin);
        return { result: fv(result) };
      }
      case "math.sin_cos": {
        const rad = (this.num(node, "angle_deg") * Math.PI) / 180;
        return { sin: fv(Math.sin(rad)), cos: fv(Math.cos(rad)) };
      }
      case "math.make_vec3":
        return { vec: vecPin(this.num(node, "x"), this.num(node, "y"), this.num(node, "z")) };
      case "math.break_vec3": {
        const v = this.vec(node, "vec");
        return { x: fv(v.x), y: fv(v.y), z: fv(v.z) };
      }
      /* ---- Curve ---- */
      case "curve.line": {
        const curve: CurveData = {
          points: [this.vec(node, "start"), this.vec(node, "end")],
          closed: false,
          kind: "Line",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.circle": {
        const curve: CurveData = {
          points: circlePoints(
            this.vec(node, "center"),
            positiveOr(this.num(node, "radius"), 1),
            clampInt(this.int(node, "segments"), 3, 256),
          ),
          closed: true,
          kind: "Circle",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.rectangle": {
        const center = this.vec(node, "center");
        const w = positiveOr(this.num(node, "width"), 1) / 2;
        const d = positiveOr(this.num(node, "depth"), 1) / 2;
        const curve: CurveData = {
          points: [
            { x: center.x - w, y: center.y - d, z: center.z },
            { x: center.x + w, y: center.y - d, z: center.z },
            { x: center.x + w, y: center.y + d, z: center.z },
            { x: center.x - w, y: center.y + d, z: center.z },
          ],
          closed: true,
          kind: "Rectangle",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.polygon": {
        const curve: CurveData = {
          points: circlePoints(
            this.vec(node, "center"),
            positiveOr(this.num(node, "radius"), 1),
            clampInt(this.int(node, "sides"), 3, 128),
          ),
          closed: true,
          kind: "Polygon",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.arc": {
        const center = this.vec(node, "center");
        const radius = positiveOr(this.num(node, "radius"), 1);
        const startDeg = finiteOr(this.num(node, "start_deg"), 0);
        const endDeg = finiteOr(this.num(node, "end_deg"), 180);
        const segments = clampInt(this.int(node, "segments"), 3, 256);
        const points: Vec3[] = [];
        for (let i = 0; i <= segments; i += 1) {
          const angle = ((startDeg + ((endDeg - startDeg) * i) / segments) * Math.PI) / 180;
          points.push({
            x: center.x + radius * Math.cos(angle),
            y: center.y + radius * Math.sin(angle),
            z: center.z,
          });
        }
        const curve: CurveData = { points, closed: false, kind: "Arc" };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.helix": {
        const origin = this.vec(node, "origin");
        const radius = positiveOr(this.num(node, "radius"), 1);
        const height = finiteOr(this.num(node, "height"), 0);
        const turns = finiteOr(this.num(node, "turns"), 0);
        const segments = clampInt(this.int(node, "segments"), 4, 512);
        const points: Vec3[] = [];
        for (let i = 0; i <= segments; i += 1) {
          const t = i / segments;
          const angle = t * turns * Math.PI * 2;
          points.push({
            x: origin.x + radius * Math.cos(angle),
            y: origin.y + radius * Math.sin(angle),
            z: origin.z + height * t,
          });
        }
        const curve: CurveData = { points, closed: false, kind: "Helix" };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.nurbs_wave": {
        const curve = nurbsWaveCurve(
          positiveOr(this.num(node, "span"), 12),
          finiteOr(this.num(node, "height"), 0),
          finiteOr(this.num(node, "amplitude"), 0),
          clampInt(this.int(node, "samples"), 4, 512),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      /* ---- Solid ---- */
      case "solid.box": {
        const mesh = makeBox(
          positiveOr(this.num(node, "width"), 2),
          positiveOr(this.num(node, "depth"), 2),
          positiveOr(this.num(node, "height"), 2),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.cylinder": {
        const mesh = makeCylinder(
          positiveOr(this.num(node, "radius"), 1),
          positiveOr(this.num(node, "height"), 1),
          clampInt(this.int(node, "segments"), 3, 128),
          this.vec(node, "base"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.sphere": {
        const u = clampInt(this.int(node, "segments"), 3, 128);
        const mesh = makeSphere(
          positiveOr(this.num(node, "radius"), 1),
          u,
          Math.max(3, Math.floor(u / 2)),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.cone": {
        const mesh = makeCone(
          positiveOr(this.num(node, "radius"), 4),
          positiveOr(this.num(node, "height"), 10),
          clampInt(this.int(node, "segments"), 3, 128),
          this.vec(node, "base"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.torus": {
        const mesh = makeTorus(
          positiveOr(this.num(node, "major_radius"), 6),
          positiveOr(this.num(node, "minor_radius"), 1.8),
          clampInt(this.int(node, "u_segments"), 3, 128),
          clampInt(this.int(node, "v_segments"), 3, 128),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.plane": {
        const mesh = makePlaneSurface(
          positiveOr(this.num(node, "width"), 20),
          positiveOr(this.num(node, "depth"), 20),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.extrude": {
        const mesh = extrudeCurveMesh(
          this.curve(node, "curve"),
          this.vec(node, "direction"),
          this.bool(node, "cap"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.revolve": {
        const mesh = revolveCurveMesh(
          this.curve(node, "curve"),
          finiteOr(this.num(node, "angle_deg"), 360),
          clampInt(this.int(node, "segments"), 3, 128),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.pipe": {
        const mesh = pipeCurveMesh(
          this.curve(node, "curve"),
          positiveOr(this.num(node, "radius"), 0.25),
          clampInt(this.int(node, "segments"), 3, 64),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.loft_tower": {
        const { mesh, curves } = loftTower(
          positiveOr(this.num(node, "radius"), 1),
          clampInt(this.int(node, "sides"), 3, 64),
          Math.max(0, finiteOr(this.num(node, "height"), 0)),
          clampInt(this.int(node, "floors"), 1, 128),
          finiteOr(this.num(node, "twist_deg"), 0),
          Math.max(0, finiteOr(this.num(node, "taper"), 1)),
        );
        return {
          geometry: { kind: "Geometry", value: mesh },
          curves: { kind: "CurveList", value: curves },
        };
      }
      /* ---- Transform ---- */
      case "transform.move":
        return { geometry: { kind: "Geometry", value: translateMesh(this.geometry(node, "geometry"), this.vec(node, "offset")) } };
      case "transform.rotate_z":
        return { geometry: { kind: "Geometry", value: rotateZMesh(this.geometry(node, "geometry"), finiteOr(this.num(node, "angle_deg"), 0), this.vec(node, "center")) } };
      case "transform.scale":
        return { geometry: { kind: "Geometry", value: scaleMesh(this.geometry(node, "geometry"), this.vec(node, "factor"), this.vec(node, "center")) } };
      case "transform.twist":
        return { geometry: { kind: "Geometry", value: twistMesh(this.geometry(node, "geometry"), finiteOr(this.num(node, "angle_deg"), 0)) } };
      case "transform.linear_array":
        return { geometry: { kind: "Geometry", value: linearArrayMesh(this.geometry(node, "geometry"), clampInt(this.int(node, "count"), 1, 128), this.vec(node, "step")) } };
      case "transform.polar_array":
        return { geometry: { kind: "Geometry", value: polarArrayMesh(this.geometry(node, "geometry"), clampInt(this.int(node, "count"), 1, 128), this.vec(node, "center"), finiteOr(this.num(node, "total_angle_deg"), 360)) } };
      case "transform.mirror": {
        const origin = this.vec(node, "origin");
        const normal = this.vec(node, "normal");
        const mirrored = transformMeshLocal(this.geometry(node, "geometry"), {
          pivot: [origin.x, origin.y, origin.z],
          mirrorNormal: [normal.x, normal.y, normal.z],
        });
        return { geometry: { kind: "Geometry", value: mirrored } };
      }
      case "transform.merge":
        return { geometry: { kind: "Geometry", value: mergeMeshes([this.geometry(node, "a"), this.geometry(node, "b")]) } };
      /* ---- Event / Flow / Output / FreeCAD as pure inputs: defaults ---- */
      default: {
        const outputs: Record<string, PinValue> = {};
        specFound.outputs.forEach((pin) => {
          outputs[pin.id] = pin.default_value
            ? cloneJson(pin.default_value)
            : defaultForPinType(pin.pin_type);
        });
        return outputs;
      }
    }
  }

  private followExec(fromNode: string, fromPin: string): void {
    const targets = this.outgoingExec.get(`${fromNode} ${fromPin}`) ?? [];
    targets.forEach((target) => this.execNode(target));
  }

  private executeViewport(node: NodeInstance): void {
    const value = this.resolveInput(node, "geometry");
    const name = this.str(node, "name");
    const layer = this.str(node, "layer");
    const r = this.int(node, "r");
    const g = this.int(node, "g");
    const b = this.int(node, "b");

    let incomingMeshes: TriMeshData[] = [];
    if (value.kind === "Geometry") incomingMeshes = [value.value];
    else if (value.kind === "GeometryList") incomingMeshes = value.value;
    if (incomingMeshes.length === 0) {
      this.diagnose(node.id, "warning", "output.viewport received no geometry.");
      return;
    }
    const multiple = incomingMeshes.length > 1;
    incomingMeshes.forEach((source, index) => {
      const mesh = cloneMesh(source);
      if (name.trim()) {
        mesh.name = multiple && index > 0 ? `${name} ${index}` : name;
      } else if (!mesh.name.trim()) {
        mesh.name = "Mesh";
      }
      if (layer.trim()) {
        mesh.layer = layer;
      } else if (!mesh.layer.trim()) {
        mesh.layer = "Default";
      }
      if (!(r === 0 && g === 0 && b === 0)) {
        const clampU8 = (v: number) => Math.min(255, Math.max(0, Math.round(v)));
        mesh.color = [clampU8(r), clampU8(g), clampU8(b)];
      }
      if (!mesh.id.trim()) mesh.id = `${node.id}-${index}`;
      this.meshes.push(mesh);
    });
  }

  private execNode(nodeId: string): void {
    if (this.execSteps >= MAX_EXEC_STEPS) {
      if (!this.execLimitReported) {
        this.execLimitReported = true;
        this.diagnose(
          nodeId, "error",
          `Maximum exec steps (${MAX_EXEC_STEPS}) exceeded; possible infinite exec loop at node '${nodeId}'.`,
        );
      }
      return;
    }
    this.execSteps += 1;
    const node = this.nodes.get(nodeId);
    if (!node) {
      this.diagnose(nodeId, "error", `Exec wire references missing node '${nodeId}'.`);
      return;
    }
    const start = performance.now();
    const specFound = this.specs.get(node.kind);
    switch (node.kind) {
      case "event.on_build":
        this.followExec(node.id, "exec");
        break;
      case "flow.sequence":
        this.followExec(node.id, "then_0");
        this.followExec(node.id, "then_1");
        this.followExec(node.id, "then_2");
        break;
      case "flow.branch":
        this.followExec(node.id, this.bool(node, "condition") ? "true_exec" : "false_exec");
        break;
      case "output.viewport":
        this.executeViewport(node);
        this.followExec(node.id, "exec");
        break;
      case "output.curve_preview": {
        const value = this.resolveInput(node, "curve");
        if (value.kind === "Curve") {
          if (value.value.points.length === 0) {
            this.diagnose(node.id, "warning", "output.curve_preview received an empty curve.");
          } else {
            this.curves.push(cloneCurve(value.value));
          }
        } else if (value.kind === "CurveList") {
          value.value.forEach((curve) => {
            if (curve.points.length > 0) this.curves.push(cloneCurve(curve));
          });
        } else {
          this.diagnose(node.id, "warning", "output.curve_preview expected a Curve input.");
        }
        this.followExec(node.id, "exec");
        break;
      }
      case "output.export_step": {
        const path = this.str(node, "path");
        if (!path.trim()) {
          this.diagnose(node.id, "warning", "output.export_step received an empty path.");
        } else {
          this.stepExportPath = path;
        }
        this.followExec(node.id, "exec");
        break;
      }
      case "freecad.sync":
        if (this.bool(node, "enabled")) this.freecadSyncRequested = true;
        this.followExec(node.id, "exec");
        break;
      default:
        if (!specFound) {
          this.diagnose(node.id, "error", `Unknown node kind '${node.kind}'.`);
        } else if (specFound.is_pure) {
          this.diagnose(
            node.id, "warning",
            `Pure node '${node.id}' (${node.kind}) was reached via an exec wire; pure nodes evaluate lazily on demand.`,
          );
          this.followExec(node.id, "exec");
        } else {
          this.followExec(node.id, "exec");
        }
        break;
    }
    this.recordTiming(nodeId, start);
  }
}

/* ===================================================================== */
/* Browser exporters (OBJ genuine; STEP/IGES lightweight fallbacks)       */
/* ===================================================================== */

function meshTriangles(mesh: TriMeshData): [number, number, number][] {
  const triangles: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      triangles.push([mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
      triangles.push([i, i + 1, i + 2]);
    }
  }
  return triangles;
}

function meshesToObj(meshes: TriMeshData[]): string {
  const lines: string[] = [
    "# OpenRhino-RS OBJ export",
    "# Written by the browser-preview bridge (the Tauri desktop app writes the same format via Rust).",
  ];
  let offset = 0;
  meshes.forEach((mesh, meshIndex) => {
    const label = mesh.name || mesh.id || `mesh_${meshIndex}`;
    lines.push(`o ${label.replace(/\s+/g, "_")}`);
    if (mesh.layer) lines.push(`g ${mesh.layer.replace(/\s+/g, "_")}`);
    mesh.positions.forEach((p) => {
      lines.push(`v ${formatNumber(p[0])} ${formatNumber(p[1])} ${formatNumber(p[2])}`);
    });
    const hasNormals = mesh.normals.length === mesh.positions.length && mesh.positions.length > 0;
    if (hasNormals) {
      mesh.normals.forEach((n) => {
        lines.push(`vn ${formatNumber(n[0])} ${formatNumber(n[1])} ${formatNumber(n[2])}`);
      });
    }
    meshTriangles(mesh).forEach(([a, b, c]) => {
      if (hasNormals) {
        lines.push(
          `f ${a + 1 + offset}//${a + 1 + offset} ${b + 1 + offset}//${b + 1 + offset} ${c + 1 + offset}//${c + 1 + offset}`,
        );
      } else {
        lines.push(`f ${a + 1 + offset} ${b + 1 + offset} ${c + 1 + offset}`);
      }
    });
    offset += mesh.positions.length;
  });
  return `${lines.join("\n")}\n`;
}

/**
 * Lightweight STEP AP214 text for browser preview: every triangle and curve
 * becomes a POLYLINE of CARTESIAN_POINTs inside a GEOMETRIC_CURVE_SET.
 * The desktop (Rust) exporter writes full faceted AP214 solids.
 */
function meshesToStep(meshes: TriMeshData[], curves: CurveData[]): string {
  const entities: string[] = [];
  const pointIds = new Map<string, number>();
  const nextId = (): number => entities.length + 1;
  const pointId = (p: Pt): number => {
    const key = `${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`;
    const existing = pointIds.get(key);
    if (existing !== undefined) return existing;
    const id = nextId();
    entities.push(
      `#${id}=CARTESIAN_POINT('',(${formatNumber(p[0])},${formatNumber(p[1])},${formatNumber(p[2])}));`,
    );
    pointIds.set(key, id);
    return id;
  };
  const itemIds: number[] = [];
  const addPolyline = (points: Pt[]): void => {
    if (points.length < 2) return;
    const refs = points.map((p) => `#${pointId(p)}`).join(",");
    const id = nextId();
    entities.push(`#${id}=POLYLINE('',(${refs}));`);
    itemIds.push(id);
  };
  meshes.forEach((mesh) => {
    meshTriangles(mesh).forEach(([a, b, c]) => {
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (pa && pb && pc) addPolyline([pa, pb, pc, pa]);
    });
  });
  curves.forEach((curve) => {
    const points = curve.points.map(toPt);
    if (curve.closed && points.length > 2) points.push(points[0]);
    addPolyline(points);
  });
  if (itemIds.length > 0) {
    const id = nextId();
    entities.push(`#${id}=GEOMETRIC_CURVE_SET('',(${itemIds.map((i) => `#${i}`).join(",")}));`);
  }
  return [
    "ISO-10303-21;",
    "HEADER;",
    "FILE_DESCRIPTION(('OpenRhino-RS browser-preview STEP export'),'2;1');",
    "FILE_NAME('openrhino_export.step','','OpenRhino-RS','OpenRhino-RS','','','');",
    "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 }'));",
    "ENDSEC;",
    "DATA;",
    ...entities,
    "ENDSEC;",
    "END-ISO-10303-21;",
    "",
  ].join("\n");
}

function igesField(value: string | number, rightAlign = true): string {
  const text = String(value);
  return rightAlign ? text.padStart(8) : text.padEnd(8);
}

function igesLine(content: string, section: string, sequence: number): string {
  return `${content.padEnd(72).slice(0, 72)}${section}${String(sequence).padStart(7)}`;
}

/**
 * Lightweight IGES text for browser preview: line-segment entities (type
 * 110) for every mesh edge and curve segment. The desktop (Rust) exporter
 * writes the full IGES exchange file.
 */
function meshesToIges(meshes: TriMeshData[], curves: CurveData[]): string {
  const segments: { a: Pt; b: Pt; label: string }[] = [];
  meshes.forEach((mesh) => {
    const label = (mesh.name || mesh.id || "mesh").slice(0, 8);
    for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
      segments.push({ a: mesh.edges[i], b: mesh.edges[i + 1], label });
    }
  });
  curves.forEach((curve) => {
    const points = curve.points.map(toPt);
    const count = curve.closed && points.length > 2 ? points.length : points.length - 1;
    for (let i = 0; i < count; i += 1) {
      segments.push({ a: points[i], b: points[(i + 1) % points.length], label: curve.kind.slice(0, 8) });
    }
  });

  const paramLines: string[] = [];
  const directoryLines: string[] = [];
  const paramPointers: number[] = [];
  segments.forEach((segment) => {
    const data =
      `110,${formatNumber(segment.a[0])},${formatNumber(segment.a[1])},${formatNumber(segment.a[2])},` +
      `${formatNumber(segment.b[0])},${formatNumber(segment.b[1])},${formatNumber(segment.b[2])};`;
    const chunks: string[] = [];
    for (let i = 0; i < data.length; i += 64) chunks.push(data.slice(i, i + 64));
    paramPointers.push(paramLines.length + 1);
    chunks.forEach((chunk) => paramLines.push(chunk.padEnd(64)));
  });
  segments.forEach((segment, index) => {
    const data =
      `110,${formatNumber(segment.a[0])},${formatNumber(segment.a[1])},${formatNumber(segment.a[2])},` +
      `${formatNumber(segment.b[0])},${formatNumber(segment.b[1])},${formatNumber(segment.b[2])};`;
    const chunkCount = Math.max(1, Math.ceil(data.length / 64));
    directoryLines.push(
      igesField(110) + igesField(paramPointers[index]) + igesField(0) + igesField(0) +
        igesField(0) + igesField(0) + igesField(0) + igesField(0) + igesField("00000000"),
    );
    directoryLines.push(
      igesField(110) + igesField(0) + igesField(0) + igesField(chunkCount) +
        igesField(0) + igesField(0) + igesField(0) + igesField(segment.label, false) + igesField(0),
    );
  });
  // Patch the directory-entry pointer (cols 65-72) into each parameter line.
  const paramSection = paramLines.map((line, i) => {
    // Find owning directory entry: pointers are the first line of each entity.
    let deNumber = 1;
    paramPointers.forEach((pointer, entityIndex) => {
      if (i + 1 >= pointer) deNumber = (entityIndex + 1) * 2 - 1;
    });
    return line + String(deNumber).padStart(8);
  });

  const startSection = [igesLine("OpenRhino-RS browser-preview IGES export;", "S", 1)];
  const globalSection = [igesLine("1H,,0,1H,,0,0,0,0,0,0,1,0.0,0;", "G", 1)];
  const directorySection = directoryLines.map((line, i) => igesLine(line, "D", i + 1));
  const parameterSection = paramSection.map((line, i) => igesLine(line, "P", i + 1));
  const terminate = igesLine(
    `S${String(startSection.length).padStart(7)}G${String(globalSection.length).padStart(7)}` +
      `D${String(directorySection.length).padStart(7)}P${String(parameterSection.length).padStart(7)}`,
    "T", 1,
  );
  return [
    ...startSection,
    ...globalSection,
    ...directorySection,
    ...parameterSection,
    terminate,
    "",
  ].join("\n");
}

/* ===================================================================== */
/* Browser OBJ import (http(s) URLs only)                                 */
/* ===================================================================== */

function parseObjText(text: string, sourceName: string): TriMeshData[] {
  const meshes: TriMeshData[] = [];
  let current = emptyMeshData(sourceName.replace(/\.[^.]*$/, "") || "imported");
  let currentNormals: Pt[] = [];
  const flush = (): void => {
    if (current.positions.length === 0) return;
    // Smooth normals when the file did not carry usable vertex normals.
    if (currentNormals.length !== current.positions.length) {
      const accumulated: Pt[] = current.positions.map(() => [0, 0, 0]);
      meshTriangles(current).forEach(([a, b, c]) => {
        const pa = current.positions[a];
        const pb = current.positions[b];
        const pc = current.positions[c];
        if (!pa || !pb || !pc) return;
        const normal = crossPt(subPt(pb, pa), subPt(pc, pa));
        accumulated[a] = addPt(accumulated[a], normal);
        accumulated[b] = addPt(accumulated[b], normal);
        accumulated[c] = addPt(accumulated[c], normal);
      });
      current.normals = accumulated.map((n) => normalizePt(n, [0, 0, 1]));
    } else {
      current.normals = currentNormals.map(copyPt);
    }
    current.id = current.name || `imported_${meshes.length}`;
    // Feature edges from face sides (deduplicated).
    const seen = new Set<string>();
    meshTriangles(current).forEach(([a, b, c]) => {
      const pairs: [number, number][] = [[a, b], [b, c], [c, a]];
      pairs.forEach(([x, y]) => {
        const key = x < y ? `${x}_${y}` : `${y}_${x}`;
        if (!seen.has(key)) {
          seen.add(key);
          const px = current.positions[x];
          const py = current.positions[y];
          if (px && py) {
            current.edges.push(copyPt(px), copyPt(py));
          }
        }
      });
    });
    meshes.push(current);
  };
  const newMesh = (name: string): void => {
    flush();
    current = emptyMeshData(name);
    currentNormals = [];
  };

  text.split(/\r?\n/).forEach((rawLine) => {
    const line = rawLine.trim();
    if (line.startsWith("o ") || line.startsWith("g ")) {
      const name = line.slice(2).trim();
      if (name && (current.positions.length > 0 || meshes.length === 0)) {
        if (line.startsWith("o ") && current.positions.length > 0) newMesh(name);
        else if (!current.name || current.name === "imported") current.name = name;
      }
    } else if (line.startsWith("v ")) {
      const parts = line.slice(2).trim().split(/\s+/).map(Number);
      if (parts.length >= 3 && parts.slice(0, 3).every(Number.isFinite)) {
        current.positions.push([parts[0], parts[1], parts[2]]);
      }
    } else if (line.startsWith("vn ")) {
      const parts = line.slice(3).trim().split(/\s+/).map(Number);
      if (parts.length >= 3) currentNormals.push([parts[0], parts[1], parts[2]]);
    } else if (line.startsWith("f ")) {
      const tokens = line.slice(2).trim().split(/\s+/).filter(Boolean);
      const resolveIndex = (token: string): number => {
        const vertexPart = Number.parseInt(token.split("/")[0], 10);
        if (!Number.isFinite(vertexPart) || vertexPart === 0) return -1;
        return vertexPart > 0 ? vertexPart - 1 : current.positions.length + vertexPart;
      };
      const indices = tokens.map(resolveIndex).filter((i) => i >= 0);
      for (let i = 1; i + 1 < indices.length; i += 1) {
        // Append a flat-shaded copy of this triangle's three vertices so the
        // resulting mesh can use per-face positions/normals directly.
        const corners = [indices[0], indices[i], indices[i + 1]]
          .map((vertexIndex) => current.positions[vertexIndex])
          .filter((p): p is Pt => p !== undefined);
        if (corners.length !== 3) continue;
        const base = current.positions.length;
        corners.forEach((corner) => current.positions.push(copyPt(corner)));
        current.indices.push(base, base + 1, base + 2);
      }
    }
  });
  flush();
  meshes.forEach((mesh, index) => {
    if (!mesh.id) mesh.id = `${mesh.name || "imported"}_${index}`;
  });
  return meshes;
}
