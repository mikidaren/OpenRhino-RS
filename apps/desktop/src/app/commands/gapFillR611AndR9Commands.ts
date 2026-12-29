/* Pre-seeded verbatim UTF-8 slice from App.tsx L7782-L8238. */
/* eslint-disable @typescript-eslint/no-explicit-any */
import { executeGapFillR611CommandLazy, executeGapFillR92CommandLazy } from "../../rhino/lazyGapFillLoader";
import { defaultArchProps } from "../../rhino/arch";
import { clone, uid } from "../sceneHelpers";
import type { CurveData, TriMeshData } from "../../types/blueprint";
import type { SubDCage } from "../../core/geometry/subd";

export type GapFillR611AndR9CommandContext = Record<string, any>;

export async function executeGapFillR611AndR9Command(ctx: GapFillR611AndR9CommandContext, name: string, rawArgs: string, options: Record<string, string>, hasExplicitArgs: boolean): Promise<boolean> {
  const {
    actionsRef, activeLayerRef, allMeshesNow, annotationsRef, archPropsMapRef, bakeTransformed,
    cameraPresetRef, capturePackValidity, centerVec, clipboardBlockLinksRef, clipboardRef, clippingPlaneRef,
    commandLayout, commit, commitSubDEntries, createSubDBoxCage, createSubDConeCage, createSubDCylinderCage, createSubDObject,
    createSubDPlaneCage, createSubDSphereCage, createSubDTorusCage, deletedMeshIdsRef, doRedo, doUndo,
    finishCreatedCurve, finishCreatedMesh, hiddenCurveIdsRef, hiddenMeshIdsRef, hoverPointRef,
    lastCreatedIdsRef, lastCurveRef, layersRef, layoutSheetRef, lockedCurveIdsRef, lockedMeshIdsRef,
    log, num, pushHistory, resolveSelected, resolveSelectedCurve, resolveSelectedCurves, resultRef,
    sceneCurvesRef, sceneMeshesRef, selectCommandCurves, selectCommandMeshes, selectedCurveIdsRef,
    selectedMeshIdsRef, setAnnotations, setCameraPreset, setCaptureSignal, setClippingPlane,
    setFitSelectedSignal, setFitSignal, setOptionsOpen, setOptionsSection, setPointsOn, setStatus,
    subdCagesRef, uniqueCurveName, uniqueMeshName,
  } = ctx;
  /* ---- Wave R6-11B: Final 134 Rhino 6.0 commands (gapFillR611.ts) ---- */
  if (
    await executeGapFillR611CommandLazy(name.toLowerCase(), rawArgs, {
      options,
      meshes: () => allMeshesNow(),
      selectedMeshes: () => resolveSelected(),
      curves: () => sceneCurvesRef.current,
      selectedCurves: () => resolveSelectedCurves(),
      selectedCurve: () => resolveSelectedCurve(),
      cursor: hoverPointRef.current as [number, number, number],
      selectedMeshIds: () => selectedMeshIdsRef.current,
      selectedCurveIds: () => selectedCurveIdsRef.current,
      hiddenMeshIds: () => hiddenMeshIdsRef.current,
      hiddenCurveIds: () => hiddenCurveIdsRef.current,
      lockedMeshIds: () => lockedMeshIdsRef.current,
      lockedCurveIds: () => lockedCurveIdsRef.current,
      layers: () => layersRef.current,
      activeLayer: () => activeLayerRef.current,
      addMesh: (mesh, label) => {
        finishCreatedMesh(mesh, label);
      },
      addMeshes: (meshes, label) => {
        if (meshes.length === 0) return true;
        const stored = meshes.map((mesh) => {
          const s = clone(mesh);
          s.id = uid("mesh");
          s.name = uniqueMeshName(s.name || label);
          s.layer = activeLayerRef.current;
          return s;
        });
        commit({
          sceneMeshes: [...sceneMeshesRef.current, ...stored],
          selectedMeshIds: stored.map((s) => s.id),
          archPropsMap: {
            ...archPropsMapRef.current,
            ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
          },
        });
        lastCreatedIdsRef.current = stored.map((s) => s.id);
        log("result", `Created ${stored.length} mesh(es) — ${label}.`);
      },
      addCurve: (curve, label) => {
        finishCreatedCurve(curve, label);
      },
      addCurves: (curves, label) => {
        if (curves.length === 0) return true;
        const stored = curves.map((curve) => {
          const s = clone(curve);
          s.id = uid("crv");
          s.name = uniqueCurveName(s.name || label);
          s.layer = activeLayerRef.current;
          s.color = s.color || ([61, 211, 245] as [number, number, number]);
          return s;
        });
        commit({
          sceneCurves: [...sceneCurvesRef.current, ...stored],
          selectedCurveIds: stored.map((s) => s.id as string),
        });
        lastCurveRef.current = stored[stored.length - 1] ?? null;
        log("result", `Created ${stored.length} curve(s) — ${label}.`);
      },
      updateMesh: (mesh) => {
        const source = allMeshesNow().find((m: any) => m.id === mesh.id);
        if (!source) return true;
        const baked = bakeTransformed([source], () => clone(mesh), "replace");
        const nextArch = { ...archPropsMapRef.current };
        const newId = baked.newIds[0];
        if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
        commit({
          sceneMeshes: baked.sceneMeshes,
          hiddenMeshIds: baked.hiddenMeshIds,
          selectedMeshIds: newId ? [newId] : [source.id],
          archPropsMap: nextArch,
        });
        lastCreatedIdsRef.current = newId ? [newId] : [];
      },
      updateCurve: (curve) => {
        const idx = sceneCurvesRef.current.findIndex((cv: any) => cv.id === curve.id);
        if (idx >= 0) {
          const stored = clone(curve);
          const next = [...sceneCurvesRef.current];
          next[idx] = stored;
          commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
          lastCurveRef.current = stored;
        } else {
          finishCreatedCurve(curve, curve.name || "Curve");
        }
      },
      removeCurves: (ids) => {
        const drop = new Set(ids);
        commit({
          sceneCurves: sceneCurvesRef.current.filter((cv: any) => !drop.has(cv.id ?? "")),
          selectedCurveIds: selectedCurveIdsRef.current.filter((id: any) => !drop.has(id)),
        });
      },
      removeMeshes: (ids) => {
        const drop = new Set(ids);
        commit({
          sceneMeshes: sceneMeshesRef.current.filter((m: any) => !drop.has(m.id)),
          deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
          selectedMeshIds: selectedMeshIdsRef.current.filter((id: any) => !drop.has(id)),
        });
      },
      selectMeshes: selectCommandMeshes,
      selectCurves: selectCommandCurves,
      setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
      setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
      setLockedMeshIds: (ids) => commit({ lockedMeshIds: ids }),
      setLockedCurveIds: (ids) => commit({ lockedCurveIds: ids }),
      setLayers: (layers) => commit({ layers }),
      setActiveLayer: (n) => commit({ activeLayer: n }),
      setPointsOn: (on) => setPointsOn(on),
      fitAll: () => setFitSignal((s: any) => s + 1),
      fitSelected: () => setFitSelectedSignal((s: any) => s + 1),
      captureViewport: () => setCaptureSignal((s: any) => s + 1),
      openOptions: (section) => {
        if (section) setOptionsSection(section);
        setOptionsOpen(true);
      },
      executeRaw: (raw) => {
        actionsRef.current.executeRaw(raw);
      },
      undo: () => doUndo(),
      redo: () => doRedo(),
      cancelPrompt: () => actionsRef.current.cancelPrompt(),
      downloadText: (filename, text) => {
        try {
          const blob = new Blob([text], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const anchor = document.createElement("a");
          anchor.href = url;
          anchor.download = filename;
          document.body.appendChild(anchor);
          anchor.click();
          anchor.remove();
          URL.revokeObjectURL(url);
        } catch {
          /* download is best-effort in the browser preview */
        }
      },
      setStatus: (text) => setStatus(text),
      log: (kind, text) => log(kind, text),
    })
  ) {
    return true;
  }
  
  /* ---- Rhino 9 SubD & NURBS commands (live Catmull-Clark engine) ---- */

  
  /* ---- Wave R9-2B: 83 remaining Rhino 9.0 commands (gapFillR92.ts) ---- */
  if (
    await executeGapFillR92CommandLazy(name.toLowerCase(), rawArgs, {
      options,
      meshes: () => allMeshesNow(),
      selectedMeshes: () => resolveSelected(),
      curves: () => sceneCurvesRef.current,
      selectedCurves: () => resolveSelectedCurves(),
      selectedCurve: () => resolveSelectedCurve(),
      cursor: hoverPointRef.current as [number, number, number],
      selectedMeshIds: () => selectedMeshIdsRef.current,
      selectedCurveIds: () => selectedCurveIdsRef.current,
      hiddenMeshIds: () => hiddenMeshIdsRef.current,
      hiddenCurveIds: () => hiddenCurveIdsRef.current,
      lockedMeshIds: () => lockedMeshIdsRef.current,
      lockedCurveIds: () => lockedCurveIdsRef.current,
      layers: () => layersRef.current,
      activeLayer: () => activeLayerRef.current,
      annotations: () => annotationsRef.current,
      layoutSheet: () => layoutSheetRef.current,
      clippingPlane: () => clippingPlaneRef.current,
      cameraPreset: () => cameraPresetRef.current,
      clipboard: () => clipboardRef.current,
      subDCages: () => subdCagesRef.current,
      addMesh: (mesh, label) => {
        finishCreatedMesh(mesh, label);
      },
      addMeshes: (meshes, label) => {
        if (meshes.length === 0) return true;
        const stored = meshes.map((mesh) => {
          const s = clone(mesh);
          s.id = uid("mesh");
          s.name = uniqueMeshName(s.name || label);
          s.layer = activeLayerRef.current;
          return s;
        });
        commit({
          sceneMeshes: [...sceneMeshesRef.current, ...stored],
          selectedMeshIds: stored.map((s) => s.id),
          archPropsMap: {
            ...archPropsMapRef.current,
            ...Object.fromEntries(stored.map((s) => [s.id, defaultArchProps(s)])),
          },
        });
        lastCreatedIdsRef.current = stored.map((s) => s.id);
        log("result", `Created ${stored.length} mesh(es) — ${label}.`);
      },
      addCurve: (curve, label) => {
        finishCreatedCurve(curve, label);
      },
      addCurves: (curves, label) => {
        if (curves.length === 0) return true;
        const stored = curves.map((curve) => {
          const s = clone(curve);
          s.id = uid("crv");
          s.name = uniqueCurveName(s.name || label);
          s.layer = activeLayerRef.current;
          s.color = s.color || ([61, 211, 245] as [number, number, number]);
          return s;
        });
        commit({
          sceneCurves: [...sceneCurvesRef.current, ...stored],
          selectedCurveIds: stored.map((s) => s.id as string),
        });
        lastCurveRef.current = stored[stored.length - 1] ?? null;
        log("result", `Created ${stored.length} curve(s) — ${label}.`);
      },
      updateMesh: (mesh) => {
        const source = allMeshesNow().find((m: any) => m.id === mesh.id);
        if (!source) return true;
        const baked = bakeTransformed([source], () => clone(mesh), "replace");
        const nextArch = { ...archPropsMapRef.current };
        const newId = baked.newIds[0];
        if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
        commit({
          sceneMeshes: baked.sceneMeshes,
          hiddenMeshIds: baked.hiddenMeshIds,
          selectedMeshIds: newId ? [newId] : [source.id],
          archPropsMap: nextArch,
        });
        lastCreatedIdsRef.current = newId ? [newId] : [];
      },
      updateCurve: (curve) => {
        const idx = sceneCurvesRef.current.findIndex((cv: any) => cv.id === curve.id);
        if (idx >= 0) {
          const stored = clone(curve);
          const next = [...sceneCurvesRef.current];
          next[idx] = stored;
          commit({ sceneCurves: next, selectedCurveIds: [curve.id as string] });
          lastCurveRef.current = stored;
        } else {
          finishCreatedCurve(curve, curve.name || "Curve");
        }
      },
      removeCurves: (ids) => {
        const drop = new Set(ids);
        commit({
          sceneCurves: sceneCurvesRef.current.filter((cv: any) => !drop.has(cv.id ?? "")),
          selectedCurveIds: selectedCurveIdsRef.current.filter((id: any) => !drop.has(id)),
        });
      },
      removeMeshes: (ids) => {
        const drop = new Set(ids);
        commit({
          sceneMeshes: sceneMeshesRef.current.filter((m: any) => !drop.has(m.id)),
          deletedMeshIds: Array.from(new Set([...deletedMeshIdsRef.current, ...ids])),
          selectedMeshIds: selectedMeshIdsRef.current.filter((id: any) => !drop.has(id)),
        });
      },
      selectMeshes: selectCommandMeshes,
      selectCurves: selectCommandCurves,
      setHiddenMeshIds: (ids) => commit({ hiddenMeshIds: ids }),
      setHiddenCurveIds: (ids) => commit({ hiddenCurveIds: ids }),
      setLockedMeshIds: (ids) => commit({ lockedMeshIds: ids }),
      setLockedCurveIds: (ids) => commit({ lockedCurveIds: ids }),
      setLayers: (layers) => commit({ layers }),
      setActiveLayer: (n) => commit({ activeLayer: n }),
      setAnnotations: (next) => {
        const prev = annotationsRef.current;
        const selectionOnly = prev.length === next.length && prev.every((a: any, i: number) => {
          const { selected: _a, ...ra } = a as any;
          const { selected: _b, ...rb } = next[i] as any;
          return JSON.stringify(ra) === JSON.stringify(rb);
        });
        if (selectionOnly) {
          annotationsRef.current = next;
          setAnnotations(next);
        } else {
          commit({ annotations: next });
        }
      },
      setLayoutSheet: commandLayout.write,
      setLayoutOpen: commandLayout.show,
      setClippingPlane: (enabled, patch) => {
        const next = { ...clippingPlaneRef.current, ...(patch ?? {}), enabled };
        clippingPlaneRef.current = next;
        setClippingPlane(next);
      },
      setCameraPreset: (preset) => setCameraPreset(preset),
      setPointsOn: (on) => setPointsOn(on),
      setClipboard: (clip) => {
        clipboardRef.current = clip;
        clipboardBlockLinksRef.current = [];
      },
      addSubDCage: (cage) => {
        createSubDObject(cage);
      },
      commitSubDCage: (id, cage) => {
        commitSubDEntries([{ id, cage }]);
      },
      fitAll: () => setFitSignal((s: any) => s + 1),
      fitSelected: () => setFitSelectedSignal((s: any) => s + 1),
      captureViewport: () => setCaptureSignal((s: any) => s + 1),
      openOptions: (section) => {
        if (section) setOptionsSection(section);
        setOptionsOpen(true);
      },
      executeRaw: (raw) => {
        actionsRef.current.executeRaw(raw);
      },
      undo: () => doUndo(),
      redo: () => doRedo(),
      cancelPrompt: () => actionsRef.current.cancelPrompt(),
      downloadText: (filename, text) => {
        try {
          const blob = new Blob([text], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const anchor = document.createElement("a");
          anchor.href = url;
          anchor.download = filename;
          document.body.appendChild(anchor);
          anchor.click();
          anchor.remove();
          URL.revokeObjectURL(url);
        } catch {
          /* download is best-effort in the browser preview */
        }
      },
      setStatus: (text) => setStatus(text),
      log: (kind, text) => log(kind, text),
    }, capturePackValidity)
  ) {
    return true;
  }
  
  if (
    name === "SubDBox" ||
    name === "SubDSphere" ||
    name === "SubDCylinder" ||
    name === "SubDTorus" ||
    name === "SubDPlane" ||
    name === "SubDCone"
  ) {
    const origin = centerVec();
    let cage: SubDCage;
    if (name === "SubDBox") {
      cage = createSubDBoxCage(
        num(["Width", "W"], 10),
        num(["Depth", "D"], 10),
        num(["Height", "H"], 10),
        origin,
      );
    } else if (name === "SubDSphere") {
      cage = createSubDSphereCage(num(["Radius", "R"], 5), origin);
    } else if (name === "SubDCylinder") {
      cage = createSubDCylinderCage(
        num(["Radius", "R"], 5),
        num(["Height", "H"], 10),
        Math.round(num(["Segments", "Sides"], 12)),
        origin,
      );
    } else if (name === "SubDTorus") {
      cage = createSubDTorusCage(
        num(["MajorRadius", "Major", "R"], 10),
        num(["MinorRadius", "Minor", "r"], 3),
        Math.round(num(["USegments", "uSegments"], 16)),
        Math.round(num(["VSegments", "vSegments"], 10)),
        origin,
      );
    } else if (name === "SubDCone") {
      cage = createSubDConeCage(
        num(["Radius", "R"], 5),
        num(["Height", "H"], 10),
        Math.round(num(["Segments", "Sides"], 12)),
        origin,
        num(["TopRadius"], 0),
      );
    } else {
      cage = createSubDPlaneCage(
        num(["Width", "W"], 10),
        num(["Height", "Depth", "H", "D"], 10),
        Math.round(num(["SegmentsX", "SX", "XSegments"], 4)),
        Math.round(num(["SegmentsY", "SY", "YSegments"], 4)),
        origin,
      );
    }
    cage.layer = activeLayerRef.current;
    createSubDObject(cage);
    return true;
  }
  return false;
}
