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
import { buildCatalog, buildPresets } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { evaluateWithBrowserLoft } from "./browserLoft";
import {
  downloadText,
  ensureExtension,
  meshesToIges,
  meshesToObj,
  meshesToStep,
  meshesToStl,
  parseObjText,
} from "../core/geometry/cadIo";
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
  return graph.nodes.some((node) => node.kind === "nurbs.loft")
    ? evaluateWithBrowserLoft(graph)
    : evaluateGraphLocal(graph);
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
