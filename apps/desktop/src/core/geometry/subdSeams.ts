import { assertSubDTraceCache, type Cache } from "./subdTraceCache";
import type { CurveData, SubObjectSelection } from "../../types/blueprint";
import { subdivisionEdgeKey, subdivideOnce, type SubDCage } from "./subd";

export type SubDSeamEdge = readonly [number, number];

/** Resolve the user's actual component picks before evaluating any geometry. */
export function resolveSeamInputs(
  cages: ReadonlyMap<string, SubDCage>,
  wholeIds: readonly string[],
  picked: readonly Pick<SubObjectSelection, "meshId" | "controlComponent">[],
  isEditable: (id: string) => unknown,
  boundaryOnly: boolean,
): Array<{ meshId:string; cage: SubDCage; edges?: readonly SubDSeamEdge[] }> {
  const edgePicks = new Map<string, SubDSeamEdge[]>();
  const componentOwners = new Set<string>();
  for (const item of picked) {
    const component = item.controlComponent;
    if (!component) continue;
    componentOwners.add(item.meshId);
    if (component.kind !== "edge") continue;
    const current = edgePicks.get(item.meshId);
    if (current) current.push(component.vertices);
    else edgePicks.set(item.meshId, [component.vertices]);
  }
  // Ctrl+Shift retains the parent's earlier whole selection. A face or
  // vertex is not a request to trace the entire cage; only explicit edge
  // picks remain eligible on that owner. Preserve other whole selections.
  const ids = new Set([...wholeIds, ...edgePicks.keys()]);
  return [...ids].flatMap((id) => {
    const cage = cages.get(id);
    if (!cage || !isEditable(id)) return [];
    const selected = edgePicks.get(id);
    if (!selected && componentOwners.has(id)) return [];
    if (!boundaryOnly) return [{ meshId:id, cage, edges: selected }];
    const incidents = new Map<string, { count: number; pair: SubDSeamEdge }>();
    for (const face of cage.faces) {
      for (let i = 0; i < face.length; i += 1) {
        const a = face[i]!, b = face[(i + 1) % face.length]!;
        const key = subdivisionEdgeKey(a, b);
        const record = incidents.get(key);
        if (record) record.count += 1;
        else incidents.set(key, { count: 1, pair: [a, b] });
      }
    }
    const edges = selected
      ? selected.filter(([a, b]) => incidents.get(subdivisionEdgeKey(a, b))?.count === 1)
      : [...incidents.values()].filter((edge) => edge.count === 1).map(({ pair }) => pair);
    return [{ meshId:id, cage, edges }];
  });
}

/** Editable polyline traces of selected cage-edge descendants on the displayed
 * mesh. An omitted selection traces all original cage edges; this does not
 * emboss, cut, or otherwise change the source shell. Re-extract after edits. */
export function seamCurves(cage: SubDCage, selection?: readonly SubDSeamEdge[], cache?:Cache): CurveData[] {
  if (cage.vertices.some((point) => !point.every(Number.isFinite))) {
    throw new Error("SubD seam coordinates must be finite");
  }
  const edges = new Map<string, SubDSeamEdge>();
  for (const face of cage.faces) {
    if (face.length < 3 || new Set(face).size !== face.length ||
        face.some((i) => !Number.isInteger(i) || i < 0 || i >= cage.vertices.length)) {
      throw new Error("SubD seam faces must contain valid, distinct vertices");
    }
    for (let i = 0; i < face.length; i += 1) {
      const a = face[i]!;
      const b = face[(i + 1) % face.length]!;
      edges.set(subdivisionEdgeKey(a, b), [Math.min(a, b), Math.max(a, b)]);
    }
  }

  const paths = new Map<string, number[]>();
  for (const [a, b] of selection ?? edges.values()) {
    const key = subdivisionEdgeKey(a, b);
    const edge = edges.get(key);
    if (!edge) throw new Error(`Invalid SubD seam edge: ${a},${b}`);
    paths.set(key, [...edge]);
  }
  if (!paths.size) return [];

  let resolved = cage;
  const level = cage.smooth ? Math.min(4, Math.max(0, Math.round(
    Number.isFinite(cage.level) ? cage.level : 2,
  ))) : 0;
  for (let i = 0; i < level; i += 1) {
    const edgePoints = new Map<string, number>();
    resolved = subdivideOnce(resolved, edgePoints);
    for (const [key, path] of paths) {
      const split = [path[0]!];
      for (let j = 1; j < path.length; j += 1) {
        const end = path[j]!;
        const middle = edgePoints.get(subdivisionEdgeKey(path[j - 1]!, end));
        if (middle === undefined) throw new Error("Unresolved SubD seam descendant");
        split.push(middle, end);
      }
      paths.set(key, split);
    }
  }
  if(cache) assertSubDTraceCache(cage,level,cache,paths.values(),resolved.vertices);
  return [...paths].map(([key, indices]) => ({
    kind: "Polyline",
    closed: false,
    name: `SubD Seam ${key}`,
    layer: cage.layer,
    points: indices.map((i) => {
      const [x, y, z] = resolved.vertices[i]!;
      return { x, y, z };
    }),
  }));
}
