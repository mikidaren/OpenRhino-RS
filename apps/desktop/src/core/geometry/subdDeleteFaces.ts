import { interiorEdgeKeys } from "./subdSoftCrease";
import type { SubDCage } from "./subd";

export interface SubDFaceDeletion<T extends SubDCage = SubDCage> {
  cage: T;
  /** Old cage-face index to new index; -1 indicates a deleted face. */
  oldToNewFace: number[];
}

const edgeKey = (a: number, b: number) => a < b ? `${a}_${b}` : `${b}_${a}`;

/** Remove exact original cage faces. Vertex IDs remain unchanged (including
 * unused vertices), matching the Rust kernel. Edges on surviving faces keep
 * their creases; orphan edges are pruned. Neither fill nor offset the hole. */
export function deleteSubDFaces<T extends SubDCage>(
  source: T,
  faceIds: readonly number[],
): SubDFaceDeletion<T> {
  if (faceIds.length === 0) throw new Error("No SubD faces selected");
  const selected = new Set(faceIds);
  for (const id of selected) {
    if (!Number.isInteger(id) || id < 0 || id >= source.faces.length) {
      throw new Error(`Invalid SubD face index: ${id}`);
    }
  }
  const faces: number[][] = [];
  const liveEdges = new Set<string>();
  const oldToNewFace = source.faces.map((face, id) => {
    if (selected.has(id)) return -1;
    for (let i = 0; i < face.length; i += 1) {
      const a = face[i]!;
      const b = face[(i + 1) % face.length]!;
      if (a !== b) liveEdges.add(edgeKey(a, b));
    }
    return faces.push([...face]) - 1;
  });
  const cage: T = {
    ...source,
    vertices: source.vertices.map(([x, y, z]) => [x, y, z]),
    color: [...source.color],
    faces,
  };
  if (source.softCreases) {
    const interior = interiorEdgeKeys(faces);
    cage.softCreases = source.softCreases.filter(([a,b]) => interior.has(edgeKey(a,b))).map(e => [...e]);
    if (!cage.softCreases.length) delete cage.softCreases;
  }
  if (source.creases) {
    cage.creases = source.creases.filter(([a, b]) => liveEdges.has(edgeKey(a, b)))
      .map(([a, b]) => [a, b]);
  }
  return { cage, oldToNewFace };
}
