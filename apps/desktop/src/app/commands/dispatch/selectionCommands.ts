import type { CommandLog,CommandCommit } from "./commandContracts";
import { planLastSelection,planGlobalSelection } from "../../globalSelection";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { SubObjectSelection,CurveData,TriMeshData } from "../../../types/blueprint";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";
import type { DraftingAnnotation } from "../../../viewport/drafting";
import type { LayerState } from "../../types";

export interface SelectionPorts {
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  sceneCurvesRef: { readonly current: CurveData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  setAnnotations: React.Dispatch<React.SetStateAction<DraftingAnnotation[]>>;
  setSelectedAnnotationId: React.Dispatch<React.SetStateAction<string | null>>;
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  previousSelectionRef?: React.MutableRefObject<{ meshes: string[]; curves: string[] }>;
  layersRef: React.MutableRefObject<LayerState[]>;
  annotationsRef: React.MutableRefObject<DraftingAnnotation[]>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  cadAnnotationPick: React.MutableRefObject<{ rows: DraftingAnnotation[]; meshes: string[]; curves: string[]; ids: Set<string>; } | null>;
  log: CommandLog;
  commit: CommandCommit;
  allMeshesNow: () => TriMeshData[];
}
export interface SelectionInput {
  name: string;
}

export function routeSelection(ports: SelectionPorts, input: SelectionInput): CommandRouteResult {
  const {
    nativeSubDSelectionRef, chainRef, subDPostSelectRef, sceneCurvesRef, hiddenMeshIdsRef,
    hiddenCurveIdsRef, setAnnotations, setSelectedAnnotationId, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, lockedCurveIdsRef, layersRef, annotationsRef, subObjectRef, lastCreatedIdsRef,
    selectedAnnotationIdRef, cadAnnotationPick, log, commit, allMeshesNow,
  } = ports;
  const { name } = input;
  const rememberPrev = (nextMeshes: readonly string[], nextCurves: readonly string[]) => {
    const pm = selectedMeshIdsRef.current, pc = selectedCurveIdsRef.current;
    if (!ports.previousSelectionRef || (!pm.length && !pc.length)) return;
    if (pm.length === nextMeshes.length && pc.length === nextCurves.length &&
        pm.every((id, i) => id === nextMeshes[i]) && pc.every((id, i) => id === nextCurves[i])) return;
    ports.previousSelectionRef.current = { meshes: [...pm], curves: [...pc] };
  };
  /* ---- Selection ---- */
  if (name === "SelAll" || name === "SelNone" || name === "SelLast") {
    const annotated = annotationsRef.current.some(a => a.selected);
    const transient = Boolean(subObjectRef.current || nativeSubDSelectionRef.current.length ||
      chainRef.current || subDPostSelectRef.current || selectedAnnotationIdRef.current || annotated);
    const current = {
      selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
    };
    const candidates = name === "SelNone" ? null : {
      meshes: allMeshesNow(), curves: sceneCurvesRef.current,
      hiddenMeshes: hiddenMeshIdsRef.current, hiddenCurves: hiddenCurveIdsRef.current,
      lockedMeshes: lockedMeshIdsRef.current, lockedCurves: lockedCurveIdsRef.current,
    };
    const plan = name === "SelLast"
      ? planLastSelection(current, transient, candidates!, lastCreatedIdsRef.current, layersRef.current)
      : planGlobalSelection(current, transient, candidates);
    if (!plan) {
      log("info", `${name}: no accessible recent selection. Check hidden or locked objects.`);
      return;
    }
    const { patch, record } = plan;
    if (name === "SelNone") {
      cadAnnotationPick.current = null;
      selectedAnnotationIdRef.current = null;
      setSelectedAnnotationId(null);
      if (annotated) {
        annotationsRef.current = annotationsRef.current.map(a => a.selected ? {...a,selected:false} : a);
        setAnnotations(annotationsRef.current);
      }
    }
    rememberPrev(patch.selectedMeshIds, patch.selectedCurveIds);
    commit(patch, record);
    log("result", name === "SelNone" ? "SelNone: selection cleared." :
      `${name}: ${patch.selectedMeshIds.length + patch.selectedCurveIds.length} object(s) selected.`);
    return;
  }
  if (name === "SelCrv") {
    const hidden = new Set(hiddenCurveIdsRef.current);
    const locked = new Set(lockedCurveIdsRef.current);
    for (const l of layersRef.current) {
      for (const id of l.layerHidden?.curveIds ?? []) hidden.add(id);
      for (const id of l.layerLocked?.curveIds ?? []) locked.add(id);
    }
    const ids = sceneCurvesRef.current
      .filter((c) => !!c.id && !hidden.has(c.id) && !locked.has(c.id))
      .map((c) => c.id as string);
    rememberPrev([], ids);
    commit({ selectedCurveIds: ids, selectedMeshIds: [] });
    log("result", `SelCrv: ${ids.length} curve(s) selected.`);
    return;
  }
  if (name === "SelSrf" || name === "SelPolysrf") {
    const hidden = new Set(hiddenMeshIdsRef.current);
    const locked = new Set(lockedMeshIdsRef.current);
    const ids = allMeshesNow()
      .filter((m) => !hidden.has(m.id) && !locked.has(m.id))
      .map((m) => m.id);
    rememberPrev(ids, []);
    commit({ selectedMeshIds: ids, selectedCurveIds: [] });
    log("result", `${name}: ${ids.length} surface(s) selected.`);
    return;
  }
  if (name === "Invert") {
    const hidden = new Set(hiddenMeshIdsRef.current);
    const hiddenCurves = new Set(hiddenCurveIdsRef.current);
    const locked = new Set(lockedMeshIdsRef.current);
    const lockedCurves = new Set(lockedCurveIdsRef.current);
    const selected = new Set(selectedMeshIdsRef.current);
    const selectedCurves = new Set(selectedCurveIdsRef.current);
    const ids = allMeshesNow()
      .filter((m) => !hidden.has(m.id) && !locked.has(m.id) && !selected.has(m.id))
      .map((m) => m.id);
    const curveIds = sceneCurvesRef.current
      .filter((c) => !hiddenCurves.has(c.id ?? "") && !lockedCurves.has(c.id ?? "") && !selectedCurves.has(c.id ?? ""))
      .map((c) => c.id as string);
    rememberPrev(ids, curveIds);
    commit({ selectedMeshIds: ids, selectedCurveIds: curveIds });
    log("result", `Invert: ${ids.length + curveIds.length} object(s) now selected.`);
    return;
  }
  return NEXT_COMMAND;
}
