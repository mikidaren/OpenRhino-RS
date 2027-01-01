/*
 * TOMO3D frontend <-> Rust bridge.
 *
 * In the Tauri desktop app every call is forwarded to the Rust core in
 * `apps/desktop/src-tauri/src/lib.rs` via `invoke` from `@tauri-apps/api/core`.
 *
 * In a plain browser (`vite preview` / `vite dev` without Tauri) there is no
 * Rust core, so this module provides a genuine lightweight JavaScript
 * fallback instead of stubs:
 *   - the full 41-node catalog (mirroring `tomo-blueprint`),
 *   - all three presets, including the Twisted Parametric Tower,
 *   - a lazy pure-node / exec-pin graph evaluator with live parametric
 *     box / cylinder / sphere / twisted-tower-loft / pipe / array mesh
 *     generators, so dragging sliders in browser mode updates the Three.js
 *     viewport immediately,
 *   - browser file downloads for STEP / IGES / OBJ exports,
 *   - OBJ import from http(s) URLs.
 */
import type { EvaluationBackend } from "../core/blueprint/evaluationRuntime";
import { workerBackend } from "../core/blueprint/workerBackend";
import {createExactBlueprintEvaluatorV2} from "../core/blueprint/exactBlueprintBackendV2";
import { invoke } from "@tauri-apps/api/core";
import type {
  BlueprintGraph,
  CurveData,
  EvaluationResult,
  NodeSpec,
  TriMeshData,
} from "../types/blueprint";
/*
 * Wave Q-25B bundle slimming: `cadIo` / `cadIoR6` (STEP/IGES/DXF/glTF/PLY/
 * SVG/PDF/.3dm serializers) are only needed on explicit export/import, so
 * they are dynamic-imported and cached via `loadCadIo()` / `loadCadIoR6()`
 * instead of weighing down `index-*.js`. The unused `parseDxf`/`parsePly`
 * re-export is dropped (callers use `cadIoImport` / `cadIoR6` directly).
 */
let cadIoPromise: Promise<typeof import("../core/geometry/cadIo")> | null = null;
let cadIoR6Promise: Promise<typeof import("../core/geometry/cadIoR6")> | null = null;

function loadCadIo(): Promise<typeof import("../core/geometry/cadIo")> {
  if (!cadIoPromise) {
    cadIoPromise = import("../core/geometry/cadIo");
  }
  return cadIoPromise;
}

function loadCadIoR6(): Promise<typeof import("../core/geometry/cadIoR6")> {
  if (!cadIoR6Promise) {
    cadIoR6Promise = import("../core/geometry/cadIoR6");
  }
  return cadIoR6Promise;
}
// Lazy editor metadata is separate from the exact host's body-port catalogue.
let catalogPromise: Promise<typeof import("../core/blueprint/catalog")> | null = null;

function loadCatalog(): Promise<typeof import("../core/blueprint/catalog")> {
  if (!catalogPromise) {
    catalogPromise = import("../core/blueprint/catalog");
  }
  return catalogPromise;
}

export {
  createCurvePrimitive,
  createPrimitiveMesh,
  extrudeCurveLocal,
  pipeCurveLocal,
  transformMeshLocal,
} from "../core/geometry/localOps";
export type { TransformMeshLocalOptions } from "../core/geometry/localOps";
export { computeMeshStats } from "../core/geometry/meshReadMetrics";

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
  const { buildCatalog } = await loadCatalog();
  return buildCatalog();
}

export async function getPresets(): Promise<BlueprintGraph[]> {
  if (isTauriRuntime()) {
    return invoke<BlueprintGraph[]>("get_presets");
  }
  const { buildPresets } = await loadCatalog();
  return buildPresets();
}

const nativeBlueprintEvaluator = createExactBlueprintEvaluatorV2({
  catalog:()=>invoke<string>("exact_blueprint_body_ports_v2"),
  evaluate:request=>invoke<string>("evaluate_exact_blueprint_v2",{request}),
});
let blueprintWasm:Promise<typeof import("tomo-body-wasm")>|undefined;
const openBlueprintWasm=()=>blueprintWasm??=import("tomo-body-wasm").then(async wasm=>{
  await wasm.default();
  return wasm;
}).catch(error=>{
  blueprintWasm=undefined;
  throw error;
});
const webBlueprintEvaluator = createExactBlueprintEvaluatorV2({
  async catalog(){return (await openBlueprintWasm()).exact_blueprint_body_ports_v2();},
  async evaluate(request){return (await openBlueprintWasm()).evaluate_exact_blueprint_v2(request);},
});

/** Formula calculations and clone reference edits have one native authority. */
export async function describeBlueprintParameters(graph:BlueprintGraph):Promise<
  {ok:true;parameters:import("../core/blueprint/parameterSurface").ParameterDescriptor[]}|{ok:false;error:string}>{
  try{
    const raw=JSON.stringify(graph);
    const text=isTauriRuntime()?await invoke<string>("describe_blueprint_parameters_v1",{graph:raw}):(await openBlueprintWasm()).describe_blueprint_parameters_v1(raw);
    const reply=JSON.parse(text);
    if(reply?.ok===true&&Array.isArray(reply.description?.parameters))return {ok:true,parameters:reply.description.parameters};
    return {ok:false,error:typeof reply?.error==="string"?reply.error:"Invalid public formula reply"};
  }catch(error){return {ok:false,error:String(error)};}
}
export async function remapBlueprintParameterFormulas(graph:BlueprintGraph,copies:ReadonlyMap<string,string>):Promise<
  {ok:true;formulas:Record<string,string>}|{ok:false;error:string}>{
  try{
    const request=JSON.stringify({graph,copies:Object.fromEntries(copies)});
    const text=isTauriRuntime()?await invoke<string>("remap_blueprint_parameter_formulas_v1",{request}):(await openBlueprintWasm()).remap_blueprint_parameter_formulas_v1(request);
    const reply=JSON.parse(text);
    if(reply?.ok===true&&reply.formulas&&typeof reply.formulas==="object"&&!Array.isArray(reply.formulas)&&Object.values(reply.formulas).every(v=>typeof v==="string"))return {ok:true,formulas:reply.formulas};
    return {ok:false,error:typeof reply?.error==="string"?reply.error:"Invalid copied formula reply"};
  }catch(error){return {ok:false,error:String(error)};}
}
export async function evaluateBlueprint(graph: BlueprintGraph): Promise<EvaluationResult> {
  return isTauriRuntime()?nativeBlueprintEvaluator(graph):webBlueprintEvaluator(graph);
}

/** Web worker transport retries the same exact Rust evaluator on worker failure. */
export function createEvaluationBackend(): EvaluationBackend {
  if (isTauriRuntime()) return { evaluate: nativeBlueprintEvaluator, dispose() {} };
  return workerBackend(webBlueprintEvaluator);
}

export async function exportStep(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
  beforeDownload?: () => void,
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_step", { meshes, curves, path });
  }
  const { downloadText, ensureExtension, meshesToStep } = await loadCadIo();
  beforeDownload?.();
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
  const { downloadText, ensureExtension, meshesToIges } = await loadCadIo();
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
  const { downloadText, ensureExtension, meshesToObj } = await loadCadIo();
  return downloadText(ensureExtension(path, ".obj"), meshesToObj(meshes), "text/plain");
}

/* Wave R6-6B2: DXF / glTF / GLB / PLY / SVG / PDF / .3dm exports.
   Tauri prefers the Rust command; if it is unavailable the browser
   download below still delivers a genuine file. */

export async function exportDxf(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
  beforeDownload?: () => void,
): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>("export_dxf", { meshes, curves, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { downloadText, ensureExtension } = await loadCadIo();
  const { meshesAndCurvesToDxf } = await loadCadIoR6();
  beforeDownload?.();
  return downloadText(
    ensureExtension(path, ".dxf"),
    meshesAndCurvesToDxf(meshes, curves),
    "application/dxf",
  );
}

export async function exportGltf(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>("export_gltf", { meshes, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { downloadText, ensureExtension } = await loadCadIo();
  const { meshesToGltfJson } = await loadCadIoR6();
  return downloadText(
    ensureExtension(path, ".gltf"),
    meshesToGltfJson(meshes),
    "model/gltf+json",
  );
}

export async function exportGlb(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>("export_glb", { meshes, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { ensureExtension } = await loadCadIo();
  const { downloadBytes, meshesToGlbBytes } = await loadCadIoR6();
  return downloadBytes(ensureExtension(path, ".glb"), meshesToGlbBytes(meshes), "model/gltf-binary");
}

export async function exportPly(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>("export_ply", { meshes, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { downloadText, ensureExtension } = await loadCadIo();
  const { meshesToPly } = await loadCadIoR6();
  return downloadText(ensureExtension(path, ".ply"), meshesToPly(meshes), "text/plain");
}

export async function exportSvg(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
  view: import("../core/geometry/cadIoR6").SheetView = "top",
): Promise<string> {
  if (isTauriRuntime()) {
    if (view !== "top") {
      return invoke<string>("export_sheet_view", { meshes, curves, path, view, format: "svg" });
    }
    try {
      return await invoke<string>("export_svg", { meshes, curves, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { downloadText, ensureExtension } = await loadCadIo();
  const { sceneToSvg2D } = await loadCadIoR6();
  return downloadText(
    ensureExtension(path, ".svg"),
    sceneToSvg2D(meshes, curves, view),
    "image/svg+xml",
  );
}

export async function exportPdf(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
  view: import("../core/geometry/cadIoR6").SheetView = "top",
): Promise<string> {
  if (isTauriRuntime()) {
    if (view !== "top") {
      return invoke<string>("export_sheet_view", { meshes, curves, path, view, format: "pdf" });
    }
    try {
      return await invoke<string>("export_pdf", { meshes, curves, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { ensureExtension } = await loadCadIo();
  const { downloadBytes, sceneToPdf2DBytes } = await loadCadIoR6();
  return downloadBytes(
    ensureExtension(path, ".pdf"),
    sceneToPdf2DBytes(meshes, curves, view),
    "application/pdf",
  );
}

export async function export3dm(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
): Promise<string> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>("export_3dm", { meshes, curves, path });
    } catch {
      /* fall through to the browser download */
    }
  }
  const { ensureExtension } = await loadCadIo();
  const { downloadBytes, meshesAndCurvesTo3dmBytes } = await loadCadIoR6();
  return downloadBytes(
    ensureExtension(path, ".3dm"),
    meshesAndCurvesTo3dmBytes(meshes, curves),
    "application/octet-stream",
  );
}

export const export3DM = export3dm;

export async function importCad(
  path: string,
): Promise<TriMeshData[]> {
  if (isTauriRuntime()) {
    return invoke<TriMeshData[]>("import_cad", {
      path,
    });
  }
  // Browser preview cannot read local files. It can, however, fetch an OBJ,
  // DXF or PLY document over http(s) and parse it into meshes.
  if (/^https?:\/\//i.test(path.trim())) {
    const response = await fetch(path.trim());
    if (!response.ok) {
      throw new Error(`Failed to fetch ${path} (HTTP ${response.status}).`);
    }
    const text = await response.text();
    const lower = path.trim().toLowerCase();
    if (lower.endsWith(".dxf")) {
      const { parseDxf } = await loadCadIoR6();
      const meshes = parseDxf(text).meshes;
      if (meshes.length === 0) {
        throw new Error(`No DXF geometry found at ${path}.`);
      }
      return meshes;
    }
    if (lower.endsWith(".ply")) {
      const { parsePly } = await loadCadIoR6();
      const meshes = parsePly(text);
      if (meshes.length === 0) {
        throw new Error(`No PLY geometry found at ${path}.`);
      }
      return meshes;
    }
    const { parseObjText } = await loadCadIo();
    const meshes = parseObjText(text, path.trim().split(/[\\/]/).pop() ?? "imported.obj");
    if (meshes.length === 0) {
      throw new Error(`No OBJ geometry found at ${path}.`);
    }
    return meshes;
  }
  throw new Error(
    `Browser preview cannot read local CAD files ("${path}"). ` +
      "Run the Tauri desktop app for STEP/IGES/FCStd import, or pass an http(s) .obj/.dxf/.ply URL.",
  );
}

export async function exportStl(meshes: TriMeshData[], path: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_stl", { meshes, path });
  }
  const { downloadText, ensureExtension, meshesToStl } = await loadCadIo();
  return downloadText(ensureExtension(path, ".stl"), meshesToStl(meshes), "model/stl");
}
