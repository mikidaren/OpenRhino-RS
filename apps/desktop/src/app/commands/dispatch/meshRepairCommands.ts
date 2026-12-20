import type { MeshEditResult } from "../../../viewport/analysisModes";
import type { TriMeshData, EvaluationResult } from "../../../types/blueprint";
import { uid } from "../../sceneHelpers";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { DocSnapshot } from "../../types";

export interface MeshRepairPorts {
  resultRef: React.MutableRefObject<EvaluationResult | null>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
}
export interface MeshRepairInput {
  name: string;
  num: (aliases: string[], fallback: number) => number;
  fillMeshHoles: (mesh: TriMeshData, maxEdges?: number) => MeshEditResult;
  reduceMesh: (mesh: TriMeshData, targetRatio?: number) => MeshEditResult;
  repairMesh: (mesh: TriMeshData, tolerance?: number) => MeshEditResult;
  unweldMesh: (mesh: TriMeshData) => MeshEditResult;
  weldMesh: (mesh: TriMeshData, tolerance?: number) => MeshEditResult;
}

export function routeMeshRepair(ports: MeshRepairPorts, input: MeshRepairInput): CommandRouteResult {
  const {
    resultRef, sceneMeshesRef, hiddenMeshIdsRef, selectedMeshIdsRef, log, commit, allMeshesNow,
    resolveSelected,
  } = ports;
  const { name, num, fillMeshHoles, reduceMesh, repairMesh, unweldMesh, weldMesh } = input;
  if (
    name === "Weld" ||
    name === "Unweld" ||
    name === "ReduceMesh" ||
    name === "FillMeshHoles" ||
    name === "RepairMesh"
  ) {
    const targets = resolveSelected();
    const pool = targets.length > 0 ? targets : allMeshesNow().slice(-1);
    if (pool.length === 0) {
      log("error", `${name}: select a mesh first.`);
      return;
    }
    const edited = new Map<string, TriMeshData>();
    const summaries: string[] = [];
    for (const source of pool) {
      let edit: MeshEditResult;
      if (name === "Weld") {
        edit = weldMesh(source, num(["Tolerance", "Tol"], 0.0001));
      } else if (name === "Unweld") {
        edit = unweldMesh(source);
      } else if (name === "ReduceMesh") {
        edit = reduceMesh(source, num(["Percentage", "Percent", "Ratio"], 50) / 100);
      } else if (name === "FillMeshHoles") {
        edit = fillMeshHoles(source, Math.round(num(["MaxEdges", "Edges"], 1024)));
      } else {
        edit = repairMesh(source, num(["Tolerance", "Tol"], 0.0001));
      }
      if (edit.mesh.positions.length === 0) {
        summaries.push(`${source.name}: ${edit.summary} (skipped empty result)`);
        continue;
      }
      edited.set(source.id, edit.mesh);
      summaries.push(`${source.name}: ${edit.summary}`);
    }
    if (edited.size === 0) {
      summaries.forEach((line) => log("error", line));
      return;
    }
    const nextScene = sceneMeshesRef.current.map((mesh) => edited.get(mesh.id) ?? mesh);
    const resultIds = new Set((resultRef.current?.meshes ?? []).map((mesh) => mesh.id));
    const additions: TriMeshData[] = [];
    const hiddenOriginals: string[] = [];
    for (const [id, mesh] of edited) {
      if (nextScene.some((candidate) => candidate.id === id)) continue;
      if (!resultIds.has(id)) continue;
      additions.push({ ...mesh, id: uid("mesh") });
      hiddenOriginals.push(id);
    }
    const hidden =
      hiddenOriginals.length > 0
        ? Array.from(new Set([...hiddenMeshIdsRef.current, ...hiddenOriginals]))
        : hiddenMeshIdsRef.current;
    commit({
      sceneMeshes: [...nextScene, ...additions],
      hiddenMeshIds: hidden,
      selectedMeshIds: additions.length > 0 ? additions.map((mesh) => mesh.id) : selectedMeshIdsRef.current,
    });
    summaries.forEach((line) => log("result", line));
    return;
  }
  return NEXT_COMMAND;
}
