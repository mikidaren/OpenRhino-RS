/* Pre-seeded verbatim UTF-8 slice from App.tsx L7118-L7781. */
/* eslint-disable @typescript-eslint/no-explicit-any */
import {
  executeGapFillR67CommandLazy,
  executeGapFillR68CommandLazy,
  executeGapFillR610CommandLazy,
  executeWorkflowCommandR69Lazy,
} from "../../rhino/lazyGapFillLoader";
import { RHINO_COMMAND_CATALOG } from "../../rhino/commands";
import { defaultArchProps } from "../../rhino/arch";
import { beginCell } from "../../rhino/unitCell";
import { explicitArrayComplete } from "../../rhino/rectangularArray";
import { namedLayerTarget } from "../../app/rhino/currentLayerMove";
import { setGumballSettings } from "../../viewport/gumballSettings";
import { cplaneFromNormal } from "../../viewport/cplane";
import { clone, uid } from "../sceneHelpers";
import type { CurveData } from "../../types/blueprint";
export type GapFillR6CommandContext = Record<string, any>;

export async function executeGapFillR6Command(ctx: GapFillR6CommandContext, name: string, rawArgs: string, options: Record<string, string>, hasExplicitArgs: boolean): Promise<boolean> {
  const {
    actionsRef, activeLayerRef, aidsRef, allMeshesNow, analysisOverlaysRef, annotationsRef,
    applyInteractiveOutcome, archPropsMapRef, arraySources, bakeTransformed,
    cameraPresetRef, clipboardBlockLinksRef, clipboardRef, clippingPlaneRef, commandLayout,
    commit, commitLinearArray, cplaneRef, deletedMeshIdsRef, displayModeRef, doRedo, doUndo,
    documentStore, executeParsed, finishCreatedCurve, finishCreatedMesh, hiddenCurveIdsRef,
    hiddenMeshIdsRef, historyLinksRef, hoverPointRef, lastCreatedIdsRef, lastCurveRef,
    lastExecutedRef, lastNonEnterCommandRef, layersRef, layoutSheetRef, lockedCurveIdsRef,
    lockedMeshIdsRef, log, mappingWidgetVisibleRef, parsed, planLayerMove, pushHistory,
    resolveSelected, resolveSelectedCurve, resolveSelectedCurves, rhinoOptionsRef,
    sceneCurvesRef, sceneLightsRef, sceneMeshesRef, selectCommandCurves, selectCommandMeshes,
    selectedCurveIdsRef, selectedLightIdRef, selectedMeshIdsRef, setAids, setAnalysisOverlays,
    setAnnotations, setCameraPreset, setCaptureSignal, setClippingPlane, setCplane,
    setDisplayMode, setFitSelectedSignal, setFitSignal, setLastCommand,
    setMappingWidgetVisible, setOptionsOpen, setOptionsSection, setOsnapFilters, setPointsOn,
    setRhinoOptions, setSceneLights, setSelectedLightId, setStatus, setTurntable,
    setUvMappings, setViewportLayout, startInteractiveSession, turntableRef,
    uniqueCurveName, uniqueMeshName, updateInteractiveSelection, uvMappingsRef, validR610,
    viewportLayoutRef,
  } = ctx;
  /* ---- Wave R6-7B: Rhino 6 Curves, Surfaces & Holes (gapFillR67.ts) ---- */
  if (
    await executeGapFillR67CommandLazy(name.toLowerCase(), rawArgs, {
      options,
      meshes: () => allMeshesNow(),
      selectedMeshes: () => resolveSelected(),
      curves: () => sceneCurvesRef.current,
      selectedCurves: () => resolveSelectedCurves(),
      selectedCurve: () => resolveSelectedCurve(),
      cursor: hoverPointRef.current as [number, number, number],
      addMesh: (mesh, label) => {
        finishCreatedMesh(mesh, label);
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
        const idx = sceneCurvesRef.current.findIndex((c: any) => c.id === curve.id);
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
          sceneCurves: sceneCurvesRef.current.filter((c: any) => !drop.has(c.id ?? "")),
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
      setDisplayMode: (mode) => setDisplayMode(mode),
      setOverlays: (patch) => {
        const next = { ...analysisOverlaysRef.current, ...patch };
        analysisOverlaysRef.current = next;
        setAnalysisOverlays(next);
      },
      log: (kind, text) => log(kind, text),
    })
  ) {
    return true;
  }
  
  // R68's mesh soup path duplicates originals and cannot preserve cage ownership.
  if (name === "Array") {
    if (!hasExplicitArgs || /^mode\s*=\s*unitcell$/i.test(rawArgs.trim())) {
      if (!selectedMeshIdsRef.current.length && !selectedCurveIdsRef.current.length) {
        const session = startInteractiveSession("Array",{},[]);
        const selecting = updateInteractiveSelection({...session,cellPostSelect:true},[]);
        applyInteractiveOutcome({status:"continue",session:selecting,logMessage:selecting.prompt});
      } else {
        const sources = arraySources("Array");
        if (sources) applyInteractiveOutcome(beginCell(cplaneRef.current, sources.meshes, sources.curves));
      }
      return true;
    }
    if (!explicitArrayComplete(parsed,"linear")) {
      log("error","Array: use Count and Step=x,y,z, or run Array on its own for rectangular counts and spacing.");
      return true;
    }
    commitLinearArray(undefined, options, "Array");
    return true;
  }
  
  /* ---- Wave R6-8B: Rhino 6 Meshes, UDT & OSnap/Modeling Aids (gapFillR68.ts) ---- */
  if (
    await executeGapFillR68CommandLazy(name.toLowerCase(), rawArgs, {
      options,
      meshes: () => allMeshesNow(),
      selectedMeshes: () => resolveSelected(),
      curves: () => sceneCurvesRef.current,
      selectedCurves: () => resolveSelectedCurves(),
      selectedCurve: () => resolveSelectedCurve(),
      cursor: hoverPointRef.current as [number, number, number],
      lockedMeshIds: () => lockedMeshIdsRef.current,
      aids: aidsRef.current,
      setGumballAlignment: (a: string) => {
        const s = a.toLowerCase();
        if (s === "world" || s === "object" || s === "cplane") setGumballSettings({ space: s });
      },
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
        const idx = sceneCurvesRef.current.findIndex((c: any) => c.id === curve.id);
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
          sceneCurves: sceneCurvesRef.current.filter((c: any) => !drop.has(c.id ?? "")),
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
      setDisplayMode: (mode) => setDisplayMode(mode),
      setOverlays: (patch) => {
        const next = { ...analysisOverlaysRef.current, ...patch };
        analysisOverlaysRef.current = next;
        setAnalysisOverlays(next);
      },
      setAids: (patch) => setAids((prev: any) => ({ ...prev, ...patch })),
      setOsnapEnabled: (enabled) => setAids((prev: any) => (prev.osnap === enabled ? prev : { ...prev, osnap: enabled })),
      setOsnapFilter: (key, enabled) => {
        setOsnapFilters((prev: any) => ({ ...prev, [key]: enabled }) as typeof prev);
      },
      setOrthoAngleDeg: (deg) =>
        setRhinoOptions((prev: any) => ({ ...prev, modelingAids: { ...prev.modelingAids, orthoAngleDeg: deg } })),
      setGridSnapStep: (step) => {
        setRhinoOptions((prev: any) => ({ ...prev, modelingAids: { ...prev.modelingAids, gridSnapStep: step } }));
        setAids((prev: any) => ({ ...prev, gridSnapStep: step }));
      },
      setOsnapRadiusPx: (px) =>
        setRhinoOptions((prev: any) => ({ ...prev, modelingAids: { ...prev.modelingAids, osnapRadiusPx: px } })),
      setCplanePlane: (origin, normal) => {
        const cp = cplaneFromNormal(origin, normal, "RemapCPlane");
        if (cp) {
          cplaneRef.current = cp;
          setCplane(cp);
        }
      },
      log: (kind, text) => log(kind, text),
    })
  ) {
    return true;
  }
  
  if (name === "ChangeToCurrentLayer" || name === "ChangeLayer") {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    const targetSpec = name === "ChangeLayer"
      ? namedLayerTarget(rawArgs, layersRef.current)
      : {name:activeLayerRef.current, create:false};
    if (!targetSpec) {
      log("error", zh ? '请指定唯一目标图层，例如 ChangeLayer Layer="首层 外墙"。'
        : 'Specify one target layer, e.g. ChangeLayer Layer="Ground Floor".');
      return true;
    }
    const target = targetSpec.name;
    const plan = planLayerMove(target, name === "ChangeToCurrentLayer" && !!rawArgs.trim(), targetSpec.create);
    if (!plan.ok) {
      const message = plan.reason === "target"
        ? (zh ? "请选择可见、未锁定的目标图层。" : "Choose a visible, unlocked target layer.")
        : (zh ? "请先选择可编辑的完整普通对象；没有移动任何对象。"
              : "Select editable whole ordinary objects first. No objects were moved.");
      log("error",name+": "+message);
      return true;
    }
    if (!plan.patch) {
      log("info",zh ? "所选对象已在目标图层。" : "The selected objects are already on the target layer.");
      return true;
    }
    commit(plan.patch);
    log("result",zh ? `已将 ${plan.count} 个对象移至「${target}」，可一次撤销。`
                    : `Moved ${plan.count} object(s) to “${target}”. Undo restores the batch.`);
    return true;
  }
  
  /* ---- Wave R6-9A: Rhino 6 Workflow, Viewports, Layers, Blocks & Drafting Order (workflowCommandsR69.ts) ---- */
  if (
    await executeWorkflowCommandR69Lazy(name.toLowerCase(), rawArgs, {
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
      sceneLights: () => sceneLightsRef.current,
      selectedLightId: () => selectedLightIdRef.current,
      uvMappings: () => uvMappingsRef.current,
      clipboard: () => clipboardRef.current,
      viewportLayout: () => viewportLayoutRef.current,
      cameraPreset: () => cameraPresetRef.current,
      displayMode: () => displayModeRef.current,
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
        const idx = sceneCurvesRef.current.findIndex((cv: CurveData) => cv.id === curve.id);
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
      setLayers: (next) => commit({ layers: next }),
      setActiveLayer: (layerName) => commit({ activeLayer: layerName }),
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
      setDisplayMode: (mode) => setDisplayMode(mode),
      setCameraPreset: (preset) => { if (commandLayout.current()) setCameraPreset(preset); },
      setViewportLayout: (layout) => { if (commandLayout.current()) setViewportLayout(layout); },
      setClippingEnabled: (enabled, patch) => {
        const next = { ...clippingPlaneRef.current, ...(patch ?? {}), enabled };
        clippingPlaneRef.current = next;
        setClippingPlane(next);
      },
      setTurntable: (on) => {
        turntableRef.current = on;
        setTurntable(on);
      },
      setPointsOn: (on) => setPointsOn(on),
      setSceneLights: (lights) => {
        sceneLightsRef.current = lights;
        setSceneLights(lights);
      },
      setSelectedLightId: (id) => {
        selectedLightIdRef.current = id;
        setSelectedLightId(id);
      },
      setUvMappings: (mappings) => {
        uvMappingsRef.current = mappings;
        setUvMappings(mappings);
      },
      setMappingWidgetVisible: (visible) => {
        mappingWidgetVisibleRef.current = visible;
        setMappingWidgetVisible(visible);
      },
      setClipboard: (clip) => {
        clipboardRef.current = clip;
        clipboardBlockLinksRef.current = [];
      },
      setCplane: (cp) => {
        cplaneRef.current = cp;
        setCplane(cp);
      },
      getCplane: () => cplaneRef.current,
      fitAll: () => setFitSignal((s: any) => s + 1),
      fitSelected: () => setFitSelectedSignal((s: any) => s + 1),
      captureViewport: () => setCaptureSignal((s: any) => s + 1),
      openOptions: (section) => {
        if (section) setOptionsSection(section);
        setOptionsOpen(true);
      },
      clearUndo: () => {
        documentStore.clear();
      },
      purgeRecordHistory: () => {
        if (historyLinksRef.current.size) pushHistory();
        historyLinksRef.current.clear();
      },
      executeRaw: (raw) => {
        actionsRef.current.executeRaw(raw);
      },
      repeatLast: () => {
        const prevCommand = lastNonEnterCommandRef.current;
        if (prevCommand) {
          lastExecutedRef.current = { ...prevCommand, options: { ...prevCommand.options } };
          setLastCommand(prevCommand.spec.name);
          void executeParsed({ ...prevCommand, options: { ...prevCommand.options } });
        } else {
          actionsRef.current.repeatLast();
        }
      },
      lastCommandName: () => lastNonEnterCommandRef.current?.spec.name ?? "",
      commandNames: () => RHINO_COMMAND_CATALOG.map((specEntry) => specEntry.name),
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
  
  /* ---- Wave R6-10B: Promoted partials + Sel* suite + Animation/Render/Camera (gapFillR610.ts) ---- */
  if (
    await executeGapFillR610CommandLazy(name.toLowerCase(), rawArgs, {
      getModelUnits: () => rhinoOptionsRef.current.units,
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
      sceneLights: () => sceneLightsRef.current,
      selectedLightId: () => selectedLightIdRef.current,
      displayMode: () => displayModeRef.current,
      cameraPreset: () => cameraPresetRef.current,
      viewportLayout: () => viewportLayoutRef.current,
      historyLinks: () => historyLinksRef.current,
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
        const idx = sceneCurvesRef.current.findIndex((cv: CurveData) => cv.id === curve.id);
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
      setDisplayMode: (mode) => setDisplayMode(mode),
      setCameraPreset: (preset) => setCameraPreset(preset),
      setViewportLayout: (layout) => setViewportLayout(layout),
      setTurntable: (on) => {
        turntableRef.current = on;
        setTurntable(on);
      },
      setPointsOn: (on) => setPointsOn(on),
      setSceneLights: (lights) => {
        sceneLightsRef.current = lights;
        setSceneLights(lights);
      },
      setSelectedLightId: (id) => {
        selectedLightIdRef.current = id;
        setSelectedLightId(id);
      },
      setCplane: (cp) => {
        cplaneRef.current = cp;
        setCplane(cp);
      },
      getCplane: () => cplaneRef.current,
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
    }, validR610)
  ) {
    return true;
  }
  
  return false;
}
