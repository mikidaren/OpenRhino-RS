import { subdivisionEdgeKey, subdivideOnce, type SubDCage } from "./subd";
import type { Pt } from "./math";

export type ControlEdge = readonly [number, number];
export interface SubDPickTopology {
  triangleFaces: number[];
  faceTriangles: number[][];
  points: Pt[];
  edges: Map<string, { edge: ControlEdge; path: Pt[] }>;
}
/** Resolve viewport hits with the same undirected key used when tracing
 * authored edges through subdivision; display diagonals have no entry. */
export function subdPickEdge(topology: SubDPickTopology, a: number, b: number) {
  return topology.edges.get(subdivisionEdgeKey(a,b));
}

const cache = new WeakMap<SubDCage, SubDPickTopology>();

/** Identity map for the display tessellation; no triangle diagonal becomes an editable edge. */
export function subdPickTopology(cage: SubDCage): SubDPickTopology {
  const existing = cache.get(cage);
  if (existing) return existing;
  let mesh = cage;
  let parents = cage.faces.map((_, i) => i);
  const edges = new Map<string, { edge: ControlEdge; indices: number[] }>();
  for (const face of cage.faces) for (let i = 0; i < face.length; i++) {
    const a = face[i]!, b = face[(i + 1) % face.length]!;
    const key = subdivisionEdgeKey(a, b);
    if (!edges.has(key)) {
      const edge: ControlEdge = a < b ? [a, b] : [b, a];
      edges.set(key, { edge, indices: [...edge] });
    }
  }
  const level = cage.smooth ? Math.min(4, Math.max(0, Math.round(Number.isFinite(cage.level) ? cage.level : 2))) : 0;
  for (let i = 0; i < level; i++) {
    const edgePoints = new Map<string, number>(), childParents: number[] = [];
    mesh = subdivideOnce(mesh, edgePoints, childParents);
    parents = childParents.map(p => parents[p]!);
    for (const record of edges.values()) {
      const old = record.indices;
      const refined = [old[0]!];
      for (let j = 1; j < old.length; j++) {
        const mid = edgePoints.get(subdivisionEdgeKey(old[j-1]!, old[j]!));
        if (mid !== undefined) refined.push(mid);
        refined.push(old[j]!);
      }
      record.indices = refined;
    }
  }
  const triangleFaces: number[] = [];
  const faceTriangles: number[][] = cage.faces.map(() => []);
  mesh.faces.forEach((f, i) => {
    const parent = parents[i]!;
    for (let k = 1; k + 1 < f.length; k++) {
      faceTriangles[parent]?.push(triangleFaces.length);
      triangleFaces.push(parent);
    }
  });
  const res: SubDPickTopology = {
    triangleFaces, faceTriangles, points: mesh.vertices.slice(0, cage.vertices.length),
    edges: new Map([...edges].map(([key, v]) => [key, { edge: v.edge, path: v.indices.map(i => mesh.vertices[i]!) }])),
  };
  cache.set(cage, res);
  return res;
}
