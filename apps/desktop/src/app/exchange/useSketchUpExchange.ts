import {importIndustrialFileB3} from "../exactIndustrialImportB3";
import { allocateCadIds } from "../../cad/allocateCadIds";
import { importArrival } from "../../cad/importArrival";
import { retainedExportNotice } from "../../cad/retainedExportNotice";
import { skpGroups } from "../../cad/skpGroups";
import { dxfScope } from "../dxfScope";
import { confirmExactSkpConversionV2, importExactAppSkpV2 } from "../exactAppSessionV2";
import { uid } from "../sceneHelpers";
import { useCallback } from "react";
import type { ExchangePorts } from "./exchangePorts";

type SketchUpExchangePorts = Pick<ExchangePorts,
  "skpAbortRef" | "documentStore" | "isTauri" | "exactV2" | "log" | "exactEligible" |
  "rhinoOptionsRef" | "allMeshesNow" | "deletedMeshIdsRef" | "sceneCurvesRef" | "annotationsRef" |
  "groupsRef" | "blockInstancesRef" | "layersRef" | "commit" | "sceneMeshesRef" |
  "selectedMeshIdsRef" | "finishImport" | "exactRegistry" | "selectedCurveIdsRef" |
  "hiddenMeshIdsRef" | "lockedMeshIdsRef" | "hiddenCurveIdsRef" | "lockedCurveIdsRef" |
  "loadSketchUp"
>;

export function useSketchUpExchange({
  skpAbortRef, documentStore, isTauri, exactV2, log, exactEligible, rhinoOptionsRef, allMeshesNow,
  deletedMeshIdsRef, sceneCurvesRef, annotationsRef, groupsRef, blockInstancesRef, layersRef,
  commit, sceneMeshesRef, selectedMeshIdsRef, finishImport, exactRegistry, selectedCurveIdsRef,
  hiddenMeshIdsRef, lockedMeshIdsRef, hiddenCurveIdsRef, lockedCurveIdsRef, loadSketchUp,
}: SketchUpExchangePorts) {
  /* Wave SKP-4: SketchUp (.skp) import. The openskp-backed reader loads only
     through the dynamic import below, so neither `openskp` nor `skpExchange`
     enters the entry chunk. A new import aborts the previous one, and the
     session/marker guard discards a result that finishes after the document
     changed underneath it. Merge is one checkpoint + one commit update
     (mirroring handleConfirmCadImport), i.e. a single Undo step. */
  const openSkpFile = useCallback(
    async (file: File) => {
      skpAbortRef.current?.abort();
      const controller = new AbortController();
      skpAbortRef.current = controller;
      const docSession = documentStore.session;
      const docMarker = documentStore.marker;
      if(exactV2.active()){await importIndustrialFileB3(exactV2,"skp",file,exactEligible,()=>!controller.signal.aborted&&documentStore.session===docSession&&documentStore.marker===docMarker,log);return;}
      if(isTauri&&await importExactAppSkpV2(exactV2,file,uid("body"),controller.signal,log,exactEligible,()=>documentStore.session===docSession&&documentStore.marker===docMarker,(count,mesh)=>confirmExactSkpConversionV2(count,mesh,rhinoOptionsRef.current.appearance.language==="zh-CN")))return;
      let rawResult: Awaited<ReturnType<typeof import("../../cad/readSkp").readSkp>>;
      try {
        const buffer = await file.arrayBuffer();
        const { readSkp } = await loadSketchUp();
        rawResult = await readSkp(buffer, controller.signal, { preserveComponentGroups: true });
      } catch (error) {
        if (controller.signal.aborted) return;
        log("error", "ImportSKP: " + (error instanceof Error ? error.message : String(error)));
        return;
      }
      if (controller.signal.aborted || documentStore.session !== docSession || documentStore.marker !== docMarker) {
        log("info", "ImportSKP: discarded stale import after document changed.");
        return;
      }
      try {
        const existingMeshes = allMeshesNow();
        /* allocateCadIds takes the CAD batch shape; SKP layers/annotations/
           stats are adapted to it (allocation only rekeys meshes/curves). */
        const toHex = (c: [number, number, number]) =>
          "#" + c.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("");
        const res = allocateCadIds(
          {
            curves: rawResult.curves,
            meshes: rawResult.meshes,
            annotations: [],
            layers: rawResult.layers.map((l) => ({
              name: l.name,
              aciColor: 0,
              rgb: l.color,
              colorHex: toHex(l.color),
              visible: l.visible,
              frozen: false,
              locked: false,
              linetype: "Continuous",
              entityCount: 0,
            })),
            originOffset: [0, 0, 0],
            stats: {
              curves: rawResult.stats.curves,
              meshes: rawResult.stats.meshes,
              annotations: 0,
              layers: rawResult.stats.layers,
              scaleApplied: 1,
            },
            warnings: rawResult.warnings,
          },
          [
            ...existingMeshes.map(m => m.id), ...deletedMeshIdsRef.current,
            ...sceneCurvesRef.current.map(c => c.id), ...annotationsRef.current.map(a => a.id),
            ...groupsRef.current.flatMap(g => g.ids),
            ...blockInstancesRef.current.flatMap(b => [b.id, ...b.objectIds]),
          ],
        );
        const mergedLayers = [...layersRef.current];
        for (const skpLayer of rawResult.layers) {
          const name = skpLayer.name || "Layer0";
          if (!mergedLayers.some((l) => l.name.toLowerCase() === name.toLowerCase())) {
            mergedLayers.push({ name, color: skpLayer.color });
          }
        }
        const arrival = importArrival(res, mergedLayers);
        const importedGroups = skpGroups(res, rawResult.owners, groupsRef.current);
        commit({
          ...(importedGroups.length ? { groups: [...groupsRef.current, ...importedGroups] } : {}),
          layers: mergedLayers,
          sceneMeshes: [...sceneMeshesRef.current, ...res.meshes],
          sceneCurves: [...sceneCurvesRef.current, ...res.curves],
          selectedMeshIds: arrival.selectedMeshIds,
          selectedCurveIds: arrival.selectedCurveIds,
        });
        if (skpAbortRef.current === controller) skpAbortRef.current = null;
        if (selectedMeshIdsRef.current !== arrival.selectedMeshIds) return;
        finishImport(arrival);
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const count = arrival.selectedMeshIds.length + arrival.selectedCurveIds.length;
        const hint = count
          ? zh ? `SelLast 可重选本批 ${count} 个对象。` : `SelLast: ${count} selectable objects.`
          : zh ? "请检查隐藏或锁定的图层。" : "Check hidden or locked layers.";
        log(
          "result",
          zh
            ? `ImportSKP：已导入 ${rawResult.stats.meshes} 个网格、${rawResult.stats.curves} 条曲线，来自 ${rawResult.stats.layers} 个 SketchUp 标签（${rawResult.version}）。${hint}`
            : `ImportSKP: imported ${rawResult.stats.meshes} mesh(es), ${rawResult.stats.curves} curve(s) across ${rawResult.stats.layers} SketchUp tag(s) (${rawResult.version}). ${hint}`,
        );
        if (rawResult.skipped.length > 0) {
          log(
            "info",
            zh
              ? `ImportSKP：${rawResult.skippedCount ?? rawResult.skipped.length} 条跳过记录：${rawResult.skipped.slice(0, 3).map((s) => s.name + ' (' + s.reason + ')').join('；')}`
              : `ImportSKP: ${rawResult.skippedCount ?? rawResult.skipped.length} skip notice(s): ${rawResult.skipped.slice(0, 3).map((s) => s.name + ' (' + s.reason + ')').join('; ')}`,
          );
        }
      } catch (error) {
        log("error", "ImportSKP: " + (error instanceof Error ? error.message : String(error)));
      }
    },
    [allMeshesNow, commit, documentStore, exactEligible, exactV2, finishImport, isTauri, loadSketchUp, log],
  );

  /* Wave SKP-4: SketchUp (.skp) export, mirroring handleExportCad's scope and
     stale-document guard. Exact B-Rep solids refuse to export as triangle
     meshes unless the caller explicitly opted into TessellateExact. */
  const handleExportSkp = useCallback(
    async (opts?: { format?: "vff" | "2017"; selectedOnly?: boolean; tessellateExact?: boolean }) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      const hasExactBrep = !!exactRegistry.current;
      if (hasExactBrep && !opts?.tessellateExact) {
        log("error", "ExportSKP: exact B-Rep solids require TessellateExact=Yes before exporting to SketchUp triangle meshes.");
        return;
      }
      const scope = dxfScope(sceneMeshesRef.current, sceneCurvesRef.current, deletedMeshIdsRef.current,
        selectedMeshIdsRef.current, selectedCurveIdsRef.current, opts?.selectedOnly ? "selected" : "all",
        opts?.selectedOnly ? hiddenMeshIdsRef.current : [], lockedMeshIdsRef.current,
        [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]);
      const meshes = scope?.meshes ?? [];
      const curves = scope?.curves ?? [];
      if (meshes.length === 0 && curves.length === 0) {
        log("error", "ExportSKP: no exportable document geometry. Bake previews first.");
        return;
      }
      const docSession = documentStore.session;
      const docRevision = documentStore.revision;
      let skpBytes: Uint8Array;
      try {
        const { exportSceneToSkpLazy } = await loadSketchUp();
        if (documentStore.session !== docSession || documentStore.revision !== docRevision) {
          log("error", "ExportSKP: document changed. Retry the export.");
          return;
        }
        skpBytes = await exportSceneToSkpLazy(
          {
            meshes,
            curves,
            layers: layersRef.current.map((l) => ({ name: l.name, color: l.color })),
            hasExactBrep,
          },
          {
            format: opts?.format,
            tessellateExact: opts?.tessellateExact,
            /* dxfScope already applied the selection; forward the id sets so
               the writer's own selectedOnly filter keeps the same meshes. */
            selectedOnly: opts?.selectedOnly,
            ...(opts?.selectedOnly
              ? {
                  selectedMeshIds: new Set(selectedMeshIdsRef.current),
                  selectedCurveIds: new Set(selectedCurveIdsRef.current),
                }
              : {}),
          },
        );
        if (documentStore.session !== docSession || documentStore.revision !== docRevision) {
          log("error", "ExportSKP: document changed. Retry the export.");
          return;
        }
      } catch (error) {
        const msg = error instanceof Error ? error.message : String(error);
        log("error", msg.startsWith("ExportSKP:") ? msg : `ExportSKP: ${msg}`);
        return;
      }
      const blob = new Blob([skpBytes.slice()], { type: "application/octet-stream" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "tomo3d-export.skp";
      anchor.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      log("result", `ExportSKP: exported ${opts?.format === "2017" ? "SketchUp 2017" : "SketchUp 2021+ VFF"} (${skpBytes.byteLength} bytes).`);
    },
    [loadSketchUp, log],
  );
  return { openSkpFile, handleExportSkp };
}
