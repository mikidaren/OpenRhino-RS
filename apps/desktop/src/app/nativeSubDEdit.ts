import type { SubDCage } from "../core/geometry/subd";
import type { SubDComponent, SubObjectSelection } from "../types/blueprint";
import { findOptString, parseNumOpt } from "./sceneHelpers";

type Edit = "CreaseSubDEdge" | "SubDCrease" | "Crease" | "RemoveCrease" | "InsertEdge" | "Bridge" | "DeleteFaces" | "Delete" | "Fill";
type ComponentPick = Pick<SubObjectSelection, "meshId" | "controlComponent">;
type Edge = [number, number];
type EditResult =
  | { ok: false; message: string }
  | { ok: true; nextCages: Map<string, SubDCage>; touched: Set<string>; changed: number };

export function isNativeSubDEdit(name: string): name is Edit {
  return isSoftCreaseEdit(name) || name === "Crease" || name === "RemoveCrease" || name === "InsertEdge" ||
    name === "Bridge" || name === "DeleteFaces" || name === "Delete" || name === "Fill";
}

export function isSoftCreaseEdit(name: string): name is "CreaseSubDEdge" | "SubDCrease" {
  return name === "CreaseSubDEdge" || name === "SubDCrease";
}

/** Bare command remains blank until the user explicitly supplies a weight. */
export function softCreaseInput(options: Record<string,string>): string {
  const fields = Object.entries(options).filter(([k,v]) => !(k === "Weight" && v === ""));
  if (fields.length > 1 || fields.some(([key]) => !/^(weight|constantweight)$/i.test(key))) {
    throw Error("Only ConstantWeight is supported. Use Crease for a hard crease.");
  }
  return fields[0]?.[1].trim().replace(/%$/, "") ?? "";
}

export function softCreasePercent(input: string): number | null {
  if (!/^(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)$/.test(input)) return null;
  const value = Number(input);
  return value >= 0 && value <= 100 ? value : null;
}

// Partition by shared vertex, but preserve pick order within each chain:
// Bridge uses that order to determine the seam, not traversal order.
function bridgeChains(edges: Edge[]): [Edge[], Edge[]] {
  const incident = new Map<number, number[]>();
  edges.forEach((edge, i) => {
    for (const v of edge) {
      if (!incident.has(v)) incident.set(v, []);
      incident.get(v)!.push(i);
    }
  });
  const groups = new Map<number, number>();
  const chains: Edge[][] = [];
  for (let i = 0; i < edges.length; i++) {
    if (groups.has(i)) continue;
    const group = chains.length;
    chains.push([]);
    const stack = [i];
    while (stack.length) {
      const j = stack.pop()!;
      if (groups.has(j)) continue;
      groups.set(j, group);
      for (const v of edges[j]!) {
        for (const k of incident.get(v) ?? []) stack.push(k);
        incident.delete(v);
      }
    }
  }
  if (chains.length !== 2) throw Error("Select two disjoint naked chains, following each chain in order.");
  edges.forEach((edge, i) => chains[groups.get(i)!]!.push(edge));
  return [chains[0]!, chains[1]!];
}

/** Stage an atomic edit. Caller owns selection eligibility, prompts, history
 * and rendering. Invalid options return an informational message; rejected
 * geometry throws without publishing even a partial cage map. */
export async function stageNativeSubDEdit(
  name: Edit,
  options: Record<string, string>,
  entries: readonly ComponentPick[],
  cages: ReadonlyMap<string, SubDCage>,
): Promise<EditResult> {
  const option = (keys: string[], fallback: string) =>
    (findOptString(options, keys) ?? fallback).toLowerCase();
  if (name === "Fill" && option(["Mode", "FaceType"], "SingleFace") !== "singleface") {
    return { ok: false, message: "Fill: only SingleFace on a complete naked SubD loop is implemented." };
  }
  if (name === "InsertEdge" && (entries.length !== 1 || option(["Type"], "Ring") !== "ring" ||
      option(["Mode"], "Full") !== "full" || option(["OffsetMode"], "Proportional") !== "proportional")) {
    return { ok: false, message: "InsertEdge: select one seed edge. This implementation supports Ring / Full / Proportional only." };
  }
  const soft = isSoftCreaseEdit(name);
  const weight = soft ? softCreasePercent(softCreaseInput(options)) : null;
  if (soft && (weight === null || !entries.length)) {
    return { ok:false, message:"Select interior SubD edges and enter a weight from 0 to 100%." };
  }
  const deleting = name === "DeleteFaces" || name === "Delete";
  const grouped = new Map<string, SubDComponent[]>();
  for (const { meshId, controlComponent } of entries) {
    if (controlComponent?.kind !== (deleting ? "face" : "edge")) throw Error("Invalid SubD control selection.");
    if (!grouped.has(meshId)) grouped.set(meshId, []);
    grouped.get(meshId)!.push(controlComponent);
  }
  if (name === "Bridge" && (grouped.size !== 1 || parseNumOpt(options, ["Segments"], 1) !== 1 ||
      !["yes", "true", "1"].includes(option(["Join"], "Yes")) ||
      ["Distance", "Straightness", "Crease"].some(key => findOptString(options, [key]) !== undefined))) {
    return { ok: false, message: "Bridge: only two naked chains on the same SubD, Segments=1 and Join=Yes, are implemented." };
  }

  const nextCages = new Map(cages);
  let changed = 0;
  for (const [id, picked] of grouped) {
    const cage = cages.get(id);
    if (!cage) throw Error("The selected SubD no longer exists.");
    if (deleting) {
      const { deleteSubDFaces } = await import("../core/geometry/subdDeleteFaces");
      const faces = picked.flatMap(c => c.kind === "face" ? [c.index] : []);
      const result = deleteSubDFaces(cage, faces);
      if (result.cage.faces.length) nextCages.set(id, result.cage);
      else nextCages.delete(id);
      changed += faces.length;
      continue;
    }
    const edges = picked.flatMap(c => c.kind === "edge" ? [c.vertices] : []);
    if (soft && weight !== null) {
      const { setSubDSoftCrease } = await import("../core/geometry/subdSoftCrease");
      const result = setSubDSoftCrease(cage, edges, weight);
      if (!result.ok) throw Error(result.error);
      nextCages.set(id,result.cage);
      changed += result.changed;
    } else if (name === "Bridge") {
      const { bridgeSubDChains } = await import("../core/geometry/subdBridge");
      const [first, second] = bridgeChains(edges);
      const result = bridgeSubDChains(cage, first, second, { segments: 1, join: true });
      nextCages.set(id, result.cage);
      changed += result.faceIds.length;
    } else if (name === "Fill") {
      const { fillSubDBoundary } = await import("../core/geometry/subdFill");
      const result = fillSubDBoundary(cage, edges);
      if (!result.ok) throw Error(result.error);
      nextCages.set(id, result.cage);
      changed++;
    } else if (name === "InsertEdge") {
      const { insertSubDEdgeRing } = await import("../core/geometry/subdInsertEdge");
      const result = insertSubDEdgeRing(cage, edges[0]!, parseNumOpt(options, ["Offset", "Ratio"], .5));
      if (!result.ok) throw Error(result.error);
      nextCages.set(id, result.cage);
      changed += result.insertedEdges.length;
    } else {
      const { setSubDControlEdgeCrease } = await import("../core/geometry/subd");
      const result = setSubDControlEdgeCrease(cage, edges, name === "Crease");
      if (!result.ok) throw Error(result.error);
      nextCages.set(id, result.cage);
      changed += result.changed;
    }
  }
  return { ok: true, nextCages, touched: new Set(grouped.keys()), changed };
}
