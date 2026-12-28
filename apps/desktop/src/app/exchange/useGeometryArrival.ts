import { importArrival } from "../../cad/importArrival";
import { clone, uid } from "../sceneHelpers";
import { useCallback } from "react";
import type { CurveData, TriMeshData } from "../../types/blueprint";
import type { ExchangePorts } from "./exchangePorts";

type GeometryArrivalPorts = Pick<ExchangePorts,
  "lastCreatedIdsRef" | "cadAnnotationPick" | "selectedAnnotationIdRef" |
  "setSelectedAnnotationId" | "selectedLightIdRef" | "setSelectedLightId" | "setLayoutMode" |
  "setImportFocus" | "documentStore" | "allMeshesNow" | "deletedMeshIdsRef" | "sceneCurvesRef" |
  "activeLayerRef" | "uniqueCurveName" | "layersRef" | "commit" | "sceneMeshesRef" |
  "selectedMeshIdsRef" | "lastCurveRef" | "log" | "tomo3dmLabel"
>;

export function useGeometryArrival({
  lastCreatedIdsRef, cadAnnotationPick, selectedAnnotationIdRef, setSelectedAnnotationId,
  selectedLightIdRef, setSelectedLightId, setLayoutMode, setImportFocus, documentStore,
  allMeshesNow, deletedMeshIdsRef, sceneCurvesRef, activeLayerRef, uniqueCurveName, layersRef,
  commit, sceneMeshesRef, selectedMeshIdsRef, lastCurveRef, log, tomo3dmLabel,
}: GeometryArrivalPorts) {
  /* ---------------- imports ---------------- */
  /** Commit browser-imported meshes + curves (fresh ids/names). */
  const finishImport = useCallback(({ selectedMeshIds, selectedCurveIds, bounds }: ReturnType<typeof importArrival>) => {
    lastCreatedIdsRef.current = [...selectedMeshIds, ...selectedCurveIds];
    // Delete gives a single light or annotation precedence over geometry.
    // A successful import replaces that pick; failures never reach here.
    cadAnnotationPick.current = null;
    selectedAnnotationIdRef.current = null; setSelectedAnnotationId(null);
    selectedLightIdRef.current = null; setSelectedLightId(null);
    if (!bounds) return;
    setLayoutMode(mode => mode === "blueprint" ? "split" : mode);
    setImportFocus({ revision: documentStore.revision, bounds });
  }, [documentStore]);

  const handleImportedGeometry = useCallback(
    (imported: { meshes: TriMeshData[]; curves: CurveData[] }, sourceName: string) => {
      if (imported.meshes.length === 0 && imported.curves.length === 0) return;
      const activeLayer = activeLayerRef.current;
      // The ordinary glTF parser's Default is a placeholder, not a source CAD layer.
      const layerlessGltf = /\.(glb|gltf)$/i.test(sourceName);
      const existing = new Set([...allMeshesNow().map(m => m.id), ...deletedMeshIdsRef.current,
        ...sceneCurvesRef.current.map(c => c.id)]);
      const freshMeshes = imported.meshes.map((m, i) => {
        const copy = clone(m);
        if (existing.has(copy.id) || !copy.id) copy.id = `${copy.id || "imported"}_import_${i}_${uid("m").slice(-4)}`;
        existing.add(copy.id);
        if (layerlessGltf || !copy.layer) copy.layer = activeLayer;
        return copy;
      });
      const storedCurves = imported.curves.map((curve) => {
        const s = clone(curve);
        s.id = uid("crv");
        s.name = uniqueCurveName(s.name || "ImportedCurve");
        s.layer = s.layer || activeLayer;
        s.color = s.color || ([61, 211, 245] as [number, number, number]);
        return s;
      });
      const arrival = importArrival({ meshes:freshMeshes, curves:storedCurves, annotations:[] }, layersRef.current);
      commit({
        ...(freshMeshes.length ? {sceneMeshes:[...sceneMeshesRef.current, ...freshMeshes]} : {}),
        ...(storedCurves.length ? {sceneCurves:[...sceneCurvesRef.current, ...storedCurves]} : {}),
        selectedMeshIds: arrival.selectedMeshIds, selectedCurveIds: arrival.selectedCurveIds,
      });
      if (selectedMeshIdsRef.current !== arrival.selectedMeshIds) return;
      finishImport(arrival);
      if (storedCurves.length > 0) lastCurveRef.current = storedCurves[storedCurves.length - 1] ?? null;
      log(
        "result",
        `Imported ${/\.3dm$/i.test(sourceName) ? tomo3dmLabel + ": " : ""}${freshMeshes.length} mesh(es) and ${storedCurves.length} curve(s) into the scene on layer ${activeLayer}.`,
      );
    },
    [allMeshesNow, commit, finishImport, log, uniqueCurveName],
  );
  return { finishImport, handleImportedGeometry };
}
