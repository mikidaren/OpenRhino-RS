import { subdivisionEdgeKey as key, type SubDCage } from "./subd";
import { readSoftCreases } from "./subdSoftCrease";
import { bridgeSubDChains } from "./subdBridge";

type Edge = readonly [number, number];
type Cage = SubDCage & {
  materialId?: string; roughness?: number; metalness?: number; opacity?: number;
};
export interface BridgeInput { id: string; cage: Cage; edges: readonly Edge[] }
interface Options { segments: number; join: boolean; crease?: boolean }
type IdMap = { vertices: number[]; faces: number[] };
export interface CageBridgeResult {
  cage: Cage; faceIds: number[];
  /** Null means append with a fresh object ID. Never delete before successful staging. */
  replaceId: string | null; removeIds: string[];
  /** Local source IDs → output IDs. -1 means not included in a detached strip. */
  firstMap: IdMap; secondMap: IdMap;
}

function validate({ cage, edges }: BridgeInput) {
  const valid = (i: number) => Number.isInteger(i) && i >= 0 && i < cage.vertices.length;
  if (cage.vertices.some(p => p.length !== 3 || !p.every(Number.isFinite)) ||
      cage.faces.some(f => f.length < 3 || !f.every(valid) || new Set(f).size !== f.length) ||
      edges.some(e => e.length !== 2 || !e.every(valid)) ||
      cage.creases?.some(([a,b]) => !valid(a) || !valid(b)) ||
      (cage.softCreases && !readSoftCreases(cage.softCreases, cage.faces, cage.creases ?? [])))
    throw Error("Bridge: invalid local cage coordinates or indices.");
}

// Reversing just the picked face would leave inconsistent twin half-edges.
// Reorient only its connected component, never unrelated islands.
function flipComponent(faces: number[][], seed: number) {
  const incident = new Map<number,number[]>();
  faces.forEach((face,i) => face.forEach(v => {
    if (!incident.has(v)) incident.set(v,[]);
    incident.get(v)!.push(i);
  }));
  const stack = [seed], flipped = new Set<number>();
  while (stack.length) {
    const vertex = stack.pop()!;
    for (const i of incident.get(vertex) ?? []) {
      if (flipped.has(i)) continue;
      flipped.add(i);
      for (const v of faces[i]) stack.push(v);
    }
    incident.delete(vertex);
  }
  return faces.map((face,i) => flipped.has(i) ? [...face].reverse() : face);
}

/** Two equal ordered naked chains, straight single strip. No welding by
 * proximity. Join=false returns only a detached patch (Rhino 9 Bridge).
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/bridge.htm */
export function bridgeSubDCages(a: BridgeInput, b: BridgeInput, opts: Options): CageBridgeResult {
  if (!a.id || !b.id || a.id === b.id || a.cage === b.cage) throw Error("Select two distinct SubDs.");
  if (!a.edges.length || a.edges.length !== b.edges.length) throw Error("Select two equal nonempty chains.");
  if (opts?.segments !== 1 || typeof opts.join !== "boolean" ||
      Object.keys(opts).some(k => !["join","crease","segments"].includes(k)) ||
      (opts.crease !== undefined && (!opts.join || typeof opts.crease !== "boolean")))
    throw Error("Bridge: only Segments=1; Crease requires Join=Yes.");
  validate(a); validate(b);
  const A = a.cage, B = b.cage;
  const tags = ["materialId", "roughness", "metalness", "opacity"] as const;
  if (opts.join && (tags.some(k => A[k] !== B[k]) || A.color.some((v,i) => v !== B.color[i])))
    throw Error("Cannot preserve conflicting object materials in one cage. Use Join=No.");

  const n = A.vertices.length;
  const offset = (i: number) => i + n;
  const right = b.edges.map(([x,y]): Edge => [offset(x),offset(y)]);
  const merged: Cage = {
    ...A, vertices: [...A.vertices, ...B.vertices],
    faces: [...A.faces, ...B.faces.map(f => f.map(offset))],
  };
  delete merged.creases;
  delete merged.softCreases;

  // Evaluate both consistent windings of B. Keep the selected closed seam,
  // preferring the shortest non-folded connectors; ties preserve orientation.
  function attempt(source: Cage) {
    const result = bridgeSubDChains(source, a.edges, right, {join:true, segments:1});
    let score = 0;
    for (const i of result.faceIds) {
      const f = result.cage.faces[i];
      for (const j of [0,2]) {
        const x = source.vertices[f[j]], y = source.vertices[f[3-j]];
        score += Math.hypot(x[0]-y[0],x[1]-y[1],x[2]-y[2]);
      }
    }
    return { ...result, score };
  }
  let best: ReturnType<typeof attempt> | undefined;
  let firstError: unknown;
  for (const reverse of [false, true]) {
    const source = reverse ? {
      ...merged,
      faces: [...A.faces, ...flipComponent(B.faces,b.edges[0][0]).map(f => f.map(offset))],
    } : merged;
    try {
      const candidate = attempt(source);
      if (!best || candidate.score < best.score) best = candidate;
    } catch (error) {
      // One winding can fold even though the other is valid. If neither
      // passes the existing topology checks, propagate the original error.
      firstError ??= error;
    }
  }
  if (!best) throw firstError;
  const {cage, faceIds} = best;
  const map = (c: Cage, v: number, f: number): IdMap => ({
    vertices: c.vertices.map((_,i) => v+i), faces: c.faces.map((_,i) => f+i),
  });
  if (!opts.join) {
    const ids = [...new Set(faceIds.flatMap(i => cage.faces[i]))];
    const index = new Map(ids.map((v,i) => [v,i]));
    const detached = (c: Cage, start: number) => ({
      vertices: c.vertices.map((_,i) => index.get(start+i) ?? -1), faces: c.faces.map(() => -1),
    });
    cage.name = "Bridge";
    cage.faces = faceIds.map(i => cage.faces[i].map(v => index.get(v)!));
    cage.vertices = ids.map(v => cage.vertices[v]);
    return { cage, faceIds: cage.faces.map((_,i) => i), replaceId:null, removeIds:[],
      firstMap:detached(A,0), secondMap:detached(B,n) };
  }
  const hard = new Map<string,[number,number]>();
  for (const [c,start] of [[A,0],[B,n]] as const) {
    for (const [u,v] of c.creases ?? []) hard.set(key(u+start,v+start), [u+start,v+start]);
    for (const [u,v,x,y] of c.softCreases ?? []) (cage.softCreases ??= []).push([u+start,v+start,x,y]);
  }
  if (opts.crease !== undefined) for (const [u,v] of [...a.edges,...right]) {
    if (opts.crease) hard.set(key(u,v), [u,v]); else hard.delete(key(u,v));
  }
  if (hard.size) cage.creases = [...hard.values()];
  return { cage, faceIds, replaceId:a.id, removeIds:[b.id],
    firstMap:map(A,0,0), secondMap:map(B,n,A.faces.length) };
}
