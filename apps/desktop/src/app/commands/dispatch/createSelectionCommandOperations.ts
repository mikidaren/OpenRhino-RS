import { sameCadSelection } from "../../captureCadSelection";
import type { CurveData, TriMeshData, Vec3 } from "../../../types/blueprint";
import type { DocSnapshot } from "../../types";

interface CreateSelectionCommandOperationsPorts {
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  previousSelectionRef: React.MutableRefObject<{ meshes: string[]; curves: string[]; }>;
  log: (kind: "error" | "command" | "info" | "result", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  allMeshesNow: () => TriMeshData[];
}

export function createSelectionCommandOperations(ports: CreateSelectionCommandOperationsPorts) {
  const {
    hiddenMeshIdsRef, hiddenCurveIdsRef, sceneCurvesRef, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, lockedCurveIdsRef, previousSelectionRef, log, commit, allMeshesNow,
  } = ports;
  /* ---- Rhino 6 selection filters ---- */
  const visibleMeshes = (): TriMeshData[] => {
    const hidden = new Set(hiddenMeshIdsRef.current);
    const locked = new Set(lockedMeshIdsRef.current);
    return allMeshesNow().filter((m) => !hidden.has(m.id) && !locked.has(m.id));
  };
  const visibleCurves = (): CurveData[] => {
    const hidden = new Set(hiddenCurveIdsRef.current);
    const locked = new Set(lockedCurveIdsRef.current);
    return sceneCurvesRef.current.filter((c) => !!c.id && !hidden.has(c.id) && !locked.has(c.id));
  };
  const rememberSelection = () => {
    previousSelectionRef.current = {
      meshes: [...selectedMeshIdsRef.current],
      curves: [...selectedCurveIdsRef.current],
    };
  };
  const applySelection = (meshIds: string[], curveIds: string[], label: string) => {
    // Repeating a filter must not consume Undo, clear Redo or replace SelPrev.
    if (!sameCadSelection(selectedMeshIdsRef.current, selectedCurveIdsRef.current, meshIds, curveIds)) {
      rememberSelection();
      commit({ selectedMeshIds: meshIds, selectedCurveIds: curveIds });
    }
    log("result", `${label}: ${meshIds.length + curveIds.length} object(s) selected.`);
  };
  const curveLength = (c: CurveData): number => {
    let len = 0;
    for (let i = 1; i < c.points.length; i += 1) {
      const a = c.points[i - 1] as Vec3;
      const b = c.points[i] as Vec3;
      len += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
    }
    if (c.closed && c.points.length > 1) {
      const a = c.points[c.points.length - 1] as Vec3;
      const b = c.points[0] as Vec3;
      len += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
    }
    return len;
  };

  return { visibleMeshes, visibleCurves, applySelection, rememberSelection, curveLength };
}
