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
  EvaluationResult,
  FreeCadInstall,
  NodeSpec,
  SyncReport,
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
/*
 * Q-6B: `localEval` (the pure-TS blueprint evaluator) is large and pulls
 * `v9Eval` → `gapFillR67/R68` with it, so it must not sit in the entry
 * chunk. `evaluateBlueprint` is already async, so the evaluator module
 * is loaded on first browser-side evaluation and cached thereafter.
 */
let localEvalPromise: Promise<typeof import("../core/blueprint/localEval")> | null = null;

function loadLocalEval(): Promise<typeof import("../core/blueprint/localEval")> {
  if (!localEvalPromise) {
    localEvalPromise = import("../core/blueprint/localEval");
  }
  return localEvalPromise;
}

/*
 * Q-6B follow-up: the blueprint catalog is only needed for browser-fallback
 * work (the Tauri runtime answers via Rust), so it is dynamic-imported on
 * first use instead of weighing down `index-*.js`. The cadIo / cadIoR6
 * serializers are likewise dynamic-only (above), so no module is both
 * statically and dynamically imported — keeping Vite free of the
 * "dynamically imported by bridge.ts but also statically imported" warning.
 */
let catalogPromise: Promise<typeof import("../core/blueprint/catalog")> | null = null;

function loadCatalog(): Promise<typeof import("../core/blueprint/catalog")> {
  if (!catalogPromise) {
    catalogPromise = import("../core/blueprint/catalog");
  }
  return catalogPromise;
}

import { mergeMeshes } from "../core/geometry/meshBuilders";

export {
  arrayMeshLinearLocal,
  arrayMeshPolarLocal,
  computeMeshStats,
  createCurvePrimitive,
  createPrimitiveMesh,
  extrudeCurveLocal,
  pipeCurveLocal,
  transformMeshLocal,
} from "../core/geometry/localOps";
export type { TransformMeshLocalOptions } from "../core/geometry/localOps";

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

export async function evaluateBlueprint(graph: BlueprintGraph): Promise<EvaluationResult> {
  if (isTauriRuntime()) {
    return invoke<EvaluationResult>("evaluate_blueprint", { graph });
  }
  const { evaluateGraphLocal } = await loadLocalEval();
  return evaluateGraphLocal(graph);
}

export async function exportStep(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_step", { meshes, curves, path });
  }
  const { downloadText, ensureExtension, meshesToStep } = await loadCadIo();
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
): Promise<string> {
  if (isTauriRuntime()) {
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
    sceneToSvg2D(meshes, curves),
    "image/svg+xml",
  );
}

export async function exportPdf(
  meshes: TriMeshData[],
  curves: CurveData[],
  path: string,
): Promise<string> {
  if (isTauriRuntime()) {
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
    sceneToPdf2DBytes(meshes, curves),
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
  customFreecadPath?: string,
): Promise<TriMeshData[]> {
  if (isTauriRuntime()) {
    return invoke<TriMeshData[]>("import_cad", {
      path,
      customFreecadPath: customFreecadPath ?? null,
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
  const { downloadText, meshesToStep } = await loadCadIo();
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
  const { downloadText, ensureExtension, meshesToStl } = await loadCadIo();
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
