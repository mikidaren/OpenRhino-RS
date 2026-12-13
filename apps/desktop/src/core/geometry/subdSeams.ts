import type { CurveData } from "../../types/blueprint";
import { subdivisionEdgeKey, subdivideOnce, type SubDCage } from "./subd";

export type SubDSeamEdge = readonly [number, number];

/** Editable polyline traces of selected cage-edge descendants on the displayed
 * mesh. An omitted selection traces all original cage edges; this does not
 * emboss, cut, or otherwise change the source shell. Re-extract after edits. */
export function seamCurves(cage: SubDCage, selection?: readonly SubDSeamEdge[]): CurveData[] {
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
