import { retainedExportNotice } from "../../cad/retainedExportNotice";
import { dxfLayerScope } from "../dxfLayerScope";
import { dxfExportIssue, dxfScope } from "../dxfScope";
import { useCallback } from "react";
import type { ExchangePorts } from "./exchangePorts";

type DxfExportPorts = Pick<ExchangePorts,
  "documentStore" | "log" | "rhinoOptionsRef" | "exactRegistry" | "cadAnnotationPick" |
  "annotationsRef" | "selectedMeshIdsRef" | "selectedCurveIdsRef" | "sceneMeshesRef" |
  "sceneCurvesRef" | "deletedMeshIdsRef" | "hiddenMeshIdsRef" | "lockedMeshIdsRef" |
  "hiddenCurveIdsRef" | "lockedCurveIdsRef" | "activeLayerRef" | "layersRef"
>;

export function useDxfExport({
  documentStore, log, rhinoOptionsRef, exactRegistry, cadAnnotationPick, annotationsRef,
  selectedMeshIdsRef, selectedCurveIdsRef, sceneMeshesRef, sceneCurvesRef, deletedMeshIdsRef,
  hiddenMeshIdsRef, lockedMeshIdsRef, hiddenCurveIdsRef, lockedCurveIdsRef, activeLayerRef,
  layersRef,
}: DxfExportPorts) {
  const handleExportCad = useCallback(
    async (selectedOnly = false, currentLayerOnly = false) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      const issue = dxfExportIssue(!!exactRegistry.current);
      if (issue) { log("error", issue); return; }
      const pick = cadAnnotationPick.current;
      const selectedAnnotationIds = selectedOnly && pick && pick.rows === annotationsRef.current &&
        pick.meshes === selectedMeshIdsRef.current && pick.curves === selectedCurveIdsRef.current
        ? pick.ids : new Set<string>();
      const selectedRows = annotationsRef.current.filter(a => selectedAnnotationIds.has(a.id));
      if (selectedRows.length !== selectedAnnotationIds.size ||
          selectedRows.some(a => a.kind !== "text" && a.kind !== "dot")) {
        log("error", "ExportCAD: reselect unique text or point annotations only."); return;
      }
      const scope = dxfScope(sceneMeshesRef.current, sceneCurvesRef.current, deletedMeshIdsRef.current,
        selectedMeshIdsRef.current, selectedCurveIdsRef.current, selectedOnly ? "selected" : "all",
        selectedOnly ? hiddenMeshIdsRef.current : [], lockedMeshIdsRef.current,
        [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]);
      const layer = activeLayerRef.current;
      const data = currentLayerOnly
        ? dxfLayerScope(layer, scope?.meshes ?? [], scope?.curves ?? [], annotationsRef.current)
        : { meshes:scope?.meshes ?? [], curves:scope?.curves ?? [], annotations:annotationsRef.current };
      if (!data) {
        log("error", `ExportCAD: no exportable document objects on current layer “${layer}”.`); return;
      }
      if (!(data.meshes.length || data.curves.length || (selectedOnly ? data.annotations.some(a => selectedAnnotationIds.has(a.id)) : data.annotations.length > 0))) {
        log("error", "ExportCAD: no matching document geometry. Bake previews first."); return;
      }
      // Reject document, visibility or applicable selection changes during a cold load.
      const sources = () => [
        documentStore.session, documentStore.revision, sceneMeshesRef.current, sceneCurvesRef.current,
        annotationsRef.current, layersRef.current, deletedMeshIdsRef.current,
        hiddenMeshIdsRef.current, lockedMeshIdsRef.current, hiddenCurveIdsRef.current, lockedCurveIdsRef.current,
        currentLayerOnly && activeLayerRef.current, selectedOnly && selectedMeshIdsRef.current,
        selectedOnly && selectedCurveIdsRef.current, selectedOnly && cadAnnotationPick.current,
      ];
      const before = sources();
      let dxf: string;
      try {
        const { exportSceneToDxf } = await import("../../cad/tomoCad");
        const stale = dxfExportIssue(!!exactRegistry.current, sources().some((value, i) => value !== before[i]));
        if (stale) { log("error", stale); return; }
        dxf = exportSceneToDxf(
          {
            ...data,
            layers: layersRef.current.filter(l => !currentLayerOnly || l.name === layer)
              .map((l) => ({ name: l.name, color: l.color })),
          },
          {
            selectedOnly,
            selectedAnnotationIds,
            selectedMeshIds: new Set(selectedMeshIdsRef.current),
            selectedCurveIds: new Set(selectedCurveIdsRef.current),
          },
        );
      } catch (error) {
        log("error", `ExportCAD: ${error instanceof Error ? error.message : String(error)}`);
        return;
      }
      const blob = new Blob([dxf], { type: "text/plain;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "tomo3d-export.dxf";
      anchor.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      log("result", `ExportCAD: exported ${currentLayerOnly ? "layer " + layer : selectedOnly ? "document selection" : "document without previews"} DXF (${dxf.length} bytes).`);
    },
    [log],
  );
  return { handleExportCad };
}
