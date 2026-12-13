import type { SubDCage } from "./subd";

type Edge = [number, number];
type Stop = "boundary" | "pole" | "non-quad";
type Owner = { face: number; slot: number };
type Result =
  | { ok: true; edges: Edge[]; closed: boolean; seedIndex: number; stops: Stop[] }
  | { ok: false; error: string };

const key = (a: number, b: number) => a < b ? a + ":" + b : b + ":" + a;
const fail = (error: string): Result => ({ ok: false, error });

/**
 * A single authored SubD edge, never a render-mesh index. Loops run through
 * regular vertices; rings cross quads. Blank ends stop rather than guessing
 * through poles or n-gons. Open chains are ordered end to end; closed chains
 * begin at the pick. The seed direction is retained for caller highlighting.
 */
export function selectSubDEdgeChain(
  cage: Pick<SubDCage, "vertices" | "faces">,
  seed: readonly [number, number],
  mode: "loop" | "ring",
): Result {
  const owners = new Map<string, Owner[]>();
  const neighbors = new Map<number, number[]>();
  const addNeighbor = (a: number, b: number) => {
    const list = neighbors.get(a);
    if (list) list.push(b); else neighbors.set(a, [b]);
  };
  for (let i = 0; i < cage.faces.length; i++) {
    const f = cage.faces[i]!;
    if (f.length < 3 || new Set(f).size !== f.length ||
        f.some(v => !Number.isInteger(v) || v < 0 || v >= cage.vertices.length)) {
      return fail("Invalid SubD control face.");
    }
    for (let slot = 0; slot < f.length; slot++) {
      const a = f[slot]!, b = f[(slot+1)%f.length]!;
      const k = key(a,b);
      const list = owners.get(k);
      if (list) list.push({ face:i, slot });
      else {
        owners.set(k, [{ face:i, slot }]);
        addNeighbor(a,b);
        addNeighbor(b,a);
      }
    }
  }

  const start = key(...seed);
  const initial = owners.get(start);
  if (!initial) return fail("Pick a real SubD control edge.");
  const nonManifold = "Selection crosses non-manifold SubD topology.";
  if (initial.length > 2) return fail(nonManifold);

  const visited = new Set([start]);
  const stops: Stop[] = [];
  const before: Edge[] = [], after: Edge[] = [];
  let closed = false;

  for (const forward of [true, false]) {
    let a = seed[forward ? 0 : 1], b = seed[forward ? 1 : 0];
    let owner: Owner | undefined = initial[forward ? 0 : 1];
    for (;;) {
      let next: Edge;
      if (mode === "ring") {
        if (!owner) { stops.push("boundary"); break; }
        const { face, slot }: Owner = owner;
        const f = cage.faces[face]!;
        if (f.length !== 4) { stops.push("non-quad"); break; }
        const c = f[(slot+2)%4]!, d = f[(slot+3)%4]!;
        next = f[slot] === a ? [d,c] : [c,d];
        const across = owners.get(key(...next))!;
        if (across.length > 2) return fail(nonManifold);
        owner = across.find(o => o.face !== face);
      } else {
        const incident = neighbors.get(b)!;
        const incoming = owners.get(key(a,b))!;
        const boundary: number[] = [], opposite: number[] = [];
        let hasNonQuad = false;
        for (const v of incident) {
          const sides = owners.get(key(b,v))!;
          if (sides.length > 2) return fail(nonManifold);
          if (sides.length === 1) boundary.push(v);
          if (sides.some(o => cage.faces[o.face]!.length !== 4)) hasNonQuad = true;
          if (!sides.some(s => incoming.some(i => i.face === s.face))) opposite.push(v);
        }
        if (boundary.length && boundary.length !== 2) return fail(nonManifold);
        if (boundary.length) {
          if (incoming.length !== 1) { stops.push("boundary"); break; }
          if (incident.length > 3) { stops.push("pole"); break; }
          next = [b, boundary.find(v => v !== a)!];
        } else {
          if (incident.length !== 4) { stops.push("pole"); break; }
          if (hasNonQuad) { stops.push("non-quad"); break; }
          if (opposite.length !== 1) return fail(nonManifold);
          next = [b, opposite[0]!];
        }
      }
      const id = key(...next);
      if (id === start) { closed = true; break; }
      if (visited.has(id)) return fail("Ambiguous SubD chain revisits an edge.");
      visited.add(id);
      if (forward) after.push(next);
      else before.push([next[1], next[0]]);
      [a,b] = next;
    }
    if (closed) break;
  }
  return { ok:true, edges:[...before.reverse(), [...seed], ...after], closed, seedIndex:before.length, stops:stops.reverse() };
}
