import type { CurveData, TriMeshData } from "../types/blueprint";
import {export3dm,exportDxf,exportGlb,exportGltf,exportIges,exportObj,exportPdf,exportPly,exportStep,exportStl,exportSvg} from "../api/bridge";
import { retainedExportNotice } from "../cad/retainedExportNotice";
import { dxfExportIssue,dxfScope } from "./dxfScope";
import { gltfExportScope } from "./gltfExportScope";
import type { FileNotice } from "./projectPersistence";

type ExportRead = {
  hasReferences:boolean; hasArchivedOwners:boolean; zh:boolean;
  meshes:TriMeshData[]; curves:CurveData[]; previewCurves:CurveData[]|undefined;
  deletedMeshes:string[]; hiddenMeshes:string[]; lockedMeshes:string[];
  selectedMeshes:string[]; selectedCurves:string[]; hiddenCurves:string[]; lockedCurves:string[];
};
type ExchangePort = {
  read:()=>ExportRead; stamp:()=>{session:object;revision:number}; hasArchivedOwners:()=>boolean;
  exactStepIssue:string; tomo3dmLabel:string; allMeshesNow:()=>TriMeshData[]; resolveSelected:()=>TriMeshData[]; log:FileNotice;
  exactFallback?:()=>{meshes:TriMeshData[];curves:CurveData[]}|undefined;
};
export function createExchangeExport({read,stamp,hasArchivedOwners,exactStepIssue,tomo3dmLabel,allMeshesNow,resolveSelected,log,exactFallback}:ExchangePort) {
  return async function exportExchange(
      kind:
        | "step"
        | "iges"
        | "obj"
        | "stl"
        | "dxf"
        | "gltf"
        | "glb"
        | "ply"
        | "svg"
        | "pdf"
        | "3dm",
      dxfMode: "auto"|"selected"|"all" = "auto",
      sheetView: import("../core/geometry/cadIoR6").SheetView = "top",
    ) {
      const state=read();
      let usedExactFallback = false;
      const isMeshExchange = kind === "obj" || kind === "stl" || kind === "gltf" || kind === "glb" || kind === "ply";
      if (isMeshExchange && !state.meshes.length && exactFallback) {
        const fallback = exactFallback();
        if (fallback && fallback.meshes.length) {
          usedExactFallback = true;
          state.meshes = fallback.meshes;
          state.curves = fallback.curves;
          state.hiddenMeshes = [];
          state.lockedMeshes = [];
          state.deletedMeshes = [];
        }
      }
      if (state.hasReferences) {
        log("error", retainedExportNotice(state.zh));
        return;
      }
      // The STEP toolbar calls this directly, bypassing command dispatch.
      if (state.hasArchivedOwners) {
        log("error", kind === "step" ? exactStepIssue : "Mesh export disabled. Use Save to preserve the B-Rep.");
        return;
      }
      // Mesh-only writers must never fall back from a curve/preview selection
      // to the entire scene. Keep all DXF handling below unchanged.
      const triangleScope = kind === "obj" || kind === "stl"
        ? dxfScope(state.meshes, [], state.deletedMeshes,
            state.selectedMeshes, state.selectedCurves, dxfMode,
            state.hiddenMeshes, [...state.hiddenMeshes, ...state.lockedMeshes])
        : undefined;
      if (triangleScope === null || (triangleScope && !triangleScope.meshes.length)) {
        log("error", `Export${kind.toUpperCase()}: no matching document mesh. Select a mesh or bake previews first.`);
        return;
      }
      // Sheets show the whole visible document regardless of selection. Pass
      // no selection or locks so the visibility filter includes locked objects.
      const sheet = kind === "svg" || kind === "pdf";
      const scope = sheet ? dxfScope(state.meshes, state.curves,
        state.deletedMeshes, [], [], "auto", state.hiddenMeshes, [], [], state.hiddenCurves)
        : kind === "dxf" ? dxfScope(state.meshes, state.curves,
        state.deletedMeshes, state.selectedMeshes, state.selectedCurves,
        dxfMode, state.hiddenMeshes, state.lockedMeshes,
        [...state.hiddenCurves, ...state.lockedCurves], state.hiddenCurves) : triangleScope;
      if (sheet && (!scope || (!scope.meshes.length && !scope.curves.length))) {
        log("error", `Export${kind.toUpperCase()}: no visible document geometry. Show objects or bake previews first.`);
        return;
      }
      if (scope === null) { log("error", "ExportDXF: no selected document geometry. Bake previews first."); return; }
      if (scope && !scope.meshes.length && !scope.curves.length) {
        log("error", "ExportDXF: no document geometry. Bake previews first."); return;
      }
      const all = scope ? [] : usedExactFallback ? state.meshes : (() => { const cur = allMeshesNow(); return cur.length ? cur : state.meshes; })();
      const hidden = new Set(state.hiddenMeshes);
      const visible = all.filter((m) => !hidden.has(m.id));
      const gltf = kind === "gltf" || kind === "glb";
      const selected = scope || gltf ? [] : resolveSelected();
      const meshes = scope?.meshes ?? (gltf
        ? gltfExportScope(all, state.hiddenMeshes, state.selectedMeshes,
            state.selectedCurves.length > 0, state.lockedMeshes)
        : (selected.length > 0 ? selected : visible.length > 0 ? visible : all));
      const curves = gltf ? [] : scope?.curves ?? [...(state.previewCurves ?? []), ...state.curves];
      if (gltf && !meshes.length) {
        const zh = state.zh;
        log("error", zh ? `Export${kind.toUpperCase()}：没有可导出的可见网格。请显示并选择网格，或清除选择以导出全部可见网格。`
          : `Export${kind.toUpperCase()}: no visible mesh to export. Show and select meshes, or clear selection to export all visible meshes.`);
        return;
      }
      if (meshes.length === 0 && curves.length === 0) {
        log("error", `Export${kind.toUpperCase()}: no geometry yet — create objects or compile the blueprint first.`);
        return;
      }
      try {
        // Native exports use stable paths that external CAD links may reference.
        const exportName = "tomo3d_export." + kind;
        let path: string;
        switch (kind) {
          case "step": {
            const {session, revision} = stamp();
            path = await exportStep(meshes, curves, exportName, () => {
              if (hasArchivedOwners()) throw new Error(exactStepIssue);
              if (session !== stamp().session || revision !== stamp().revision)
                throw new Error("Document changed. Retry the export.");
            });
            break;
          }
          case "iges":
            path = await exportIges(meshes, curves, exportName);
            break;
          case "stl":
            path = await exportStl(meshes, exportName);
            break;
          case "dxf": {
            const {session, revision} = stamp();
            path = await exportDxf(meshes, curves, exportName, () => {
              const issue = dxfExportIssue(hasArchivedOwners(),
                session !== stamp().session || revision !== stamp().revision);
              if (issue) throw new Error(issue);
            });
            break;
          }
          case "gltf":
            path = await exportGltf(meshes, exportName);
            break;
          case "glb":
            path = await exportGlb(meshes, exportName);
            break;
          case "ply":
            path = await exportPly(meshes, exportName);
            break;
          case "svg":
            path = await exportSvg(meshes, curves, exportName, sheetView);
            break;
          case "pdf":
            path = await exportPdf(meshes, curves, exportName, sheetView);
            break;
          case "3dm":
            path = await export3dm(meshes, curves, exportName);
            break;
          default:
            path = await exportObj(meshes, exportName);
            break;
        }
        if (triangleScope) {
          const range = triangleScope.selectedOnly ? "selected document meshes" : "all visible document meshes";
          log("result", `Exported ${kind.toUpperCase()} → ${path} (${range}: ${meshes.length}, no previews).`);
          return;
        }
        log(
          "result",
          `Exported ${kind === "3dm" ? tomo3dmLabel : kind.toUpperCase()} → ${path} (${meshes.length} mesh(es), ${curves.length} curve(s)` +
            `${sheet ? ", all visible document geometry including locked objects, no previews" : scope ? (scope.selectedOnly ? ", document selection only" : ", document only, no previews") : selected.length > 0 ? ", selection only" : ""}).`,
        );
      } catch (e) {
        log("error", `Export ${kind === "3dm" ? tomo3dmLabel : kind.toUpperCase()} failed: ${e instanceof Error ? e.message : String(e)}`);
      }
  }
}
