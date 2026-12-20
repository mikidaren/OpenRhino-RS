import { computeMeshStats } from "../../../api/bridge";
import type { SubDCage } from "../../../core/geometry/subd";
import type { TriMeshData, EvaluationResult } from "../../../types/blueprint";
import type { DocSnapshot } from "../../types";

interface CreateSubdCommandOperationsPorts {
  resultRef: React.MutableRefObject<EvaluationResult | null>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  log: (kind: "error" | "command" | "info" | "result", text: string, warnings?: readonly string[] | undefined) => void;
  pushHistory: () => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  allMeshesNow: () => TriMeshData[];
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number] | undefined, subD?: SubDCage | undefined, selection?: "preserve-curves" | "mesh-only") => TriMeshData;
  cloneSubDCage: (cage: SubDCage) => SubDCage;
  subdCageToMesh: (cage: SubDCage, id: string) => TriMeshData;
}

export function createSubdCommandOperations(ports: CreateSubdCommandOperationsPorts) {
  const {
    resultRef, sceneMeshesRef, hiddenMeshIdsRef, selectedMeshIdsRef, lastCreatedIdsRef, subdCagesRef,
    log, pushHistory, commit, allMeshesNow, finishCreatedMesh, cloneSubDCage, subdCageToMesh,
  } = ports;
  /* ---- Wave R6-11B & R9-2B (dispatched after SubD helpers via ./app/commands/gapFillR611AndR9Commands) ---- */
  /* ---- Rhino 9 SubD & NURBS commands (live Catmull-Clark engine) ---- */
  const lastSubDEntry = (): { id: string; cage: SubDCage } | null => {
    const ids = [...subdCagesRef.current.keys()];
    for (let i = ids.length - 1; i >= 0; i -= 1) {
      const id = ids[i] as string;
      const cage = subdCagesRef.current.get(id);
      if (cage && allMeshesNow().some((m) => m.id === id)) return { id, cage };
    }
    return null;
  };
  const selectedSubDEntries = (): Array<{ id: string; cage: SubDCage }> =>
    selectedMeshIdsRef.current.flatMap((id) => {
      const cage = subdCagesRef.current.get(id);
      return cage ? [{ id, cage }] : [];
    });
  const resolveSubDEntries = (): Array<{ id: string; cage: SubDCage }> => {
    const selected = selectedSubDEntries();
    if (selected.length > 0) return selected;
    const last = lastSubDEntry();
    return last ? [last] : [];
  };
  const commitSubDEntries = (
    entries: Array<{ id: string; cage: SubDCage }>,
    record = true,
  ): Map<string, TriMeshData> => {
    if (record) pushHistory();
    const meshesById = new Map(
      entries.map((e) => [e.id, subdCageToMesh(e.cage, e.id)] as const),
    );
    let nextScene = sceneMeshesRef.current.map((m) => meshesById.get(m.id) ?? m);
    let nextHidden = hiddenMeshIdsRef.current;
    const blueprintIds = new Set((resultRef.current?.meshes ?? []).map((m) => m.id));
    for (const entry of entries) {
      subdCagesRef.current.set(entry.id, entry.cage);
      if (!nextScene.some((m) => m.id === entry.id)) {
        nextScene = [...nextScene, meshesById.get(entry.id) as TriMeshData];
        if (blueprintIds.has(entry.id) && !nextHidden.includes(entry.id)) {
          nextHidden = [...nextHidden, entry.id];
        }
      }
    }
    commit({
      sceneMeshes: nextScene,
      hiddenMeshIds: nextHidden,
      selectedMeshIds: entries.map((e) => e.id),
    }, false);
    lastCreatedIdsRef.current = entries.map((e) => e.id);
    return meshesById;
  };
  const createSubDObject = (cage: SubDCage): TriMeshData => {
    const created = finishCreatedMesh(subdCageToMesh(cage, ""), cage.name, cage.color, cage);
    cage.layer = created.layer;
    cage.name = created.name;
    subdCagesRef.current.set(created.id, cage);
    const stats = computeMeshStats(created);
    log(
      "info",
      `${created.name}: SubD cage ${cage.vertices.length} verts / ${cage.faces.length} faces, ` +
        `smooth level ${cage.level} -> ${stats.triangles} triangles. Tab toggles Smooth/Box Cage, ToNURBS converts.`,
    );
    return created;
  };
  const applyToSubD = (
    label: string,
    operation: (cage: SubDCage) => SubDCage,
    success: (cage: SubDCage) => string,
  ): boolean => {
    const target = resolveSubDEntries()[0];
    if (!target) {
      log("info", `${label}: no SubD object yet — run SubDBox/SubDSphere first.`);
      return false;
    }
    const next = operation(cloneSubDCage(target.cage));
    next.name = target.cage.name;
    next.layer = target.cage.layer;
    commitSubDEntries([{ id: target.id, cage: next }]);
    log("result", success(next));
    return true;
  };


  return { lastSubDEntry, selectedSubDEntries, resolveSubDEntries, commitSubDEntries, createSubDObject, applyToSubD };
}
