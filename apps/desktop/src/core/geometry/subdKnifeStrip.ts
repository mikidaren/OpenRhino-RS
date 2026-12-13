import { addPt, crossPt, dotPt, scalePt, subPt, type Pt } from "./math";
import { cloneSubDCage, subdivisionEdgeKey as key, type SubDCage } from "./subd";

export interface KnifeCrossing {
  /** Directed authored cage edge. t=0 is the first vertex, t=1 the second. */
  edge: readonly [number, number];
  t: number;
}
type Pair = [number, number];
type KnifeResult =
  | { ok: false; error: string }
  | { ok: true; cage: SubDCage; insertedVertices: number[]; insertedEdges: Pair[]; facePairs: Pair[] };
const fail = (error: string): KnifeResult => ({ ok: false, error });
const side = (face: number[], i: number) => key(face[i]!, face[(i+1)%face.length]!);

// A positive turn at each corner in the parent normal's projection prevents
// concave, singular or folded quads from silently inverting a child.
function positiveTurns(face: number[], points: Pt[], normal: Pt): boolean {
  return face.every((v,i) => {
    const p = points[v]!;
    const incoming = subPt(p, points[face[(i+3)%4]!]!);
    const outgoing = subPt(points[face[(i+1)%4]!]!, p);
    const turn = dotPt(crossPt(incoming, outgoing), normal);
    return Number.isFinite(turn) && turn > 0;
  });
}

/** Selected-face Knife topology only. Input is an explicit open strip of
 * convex quads with one ordered, opposite-edge segment per face. A viewport
 * caller must resolve the projected box-mode polyline first; this never
 * guesses a view, expands to a full ring, trims a side, or makes a cap.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/knife.htm */
export function knifeSubDStrip(
  cage: SubDCage, faceIds: readonly number[], crossings: readonly KnifeCrossing[],
): KnifeResult {
  if (!faceIds.length || crossings.length !== faceIds.length + 1 ||
      new Set(faceIds).size !== faceIds.length) {
    return fail("Specify N distinct faces and N+1 ordered edge crossings.");
  }
  const owners = new Map<string, { face: number; slot: number }[]>();
  for (const fi of faceIds) {
    const face = cage.faces[fi];
    if (!Number.isInteger(fi) || face?.length !== 4 || new Set(face).size !== 4) {
      return fail("Only distinct authored quad faces are supported.");
    }
    for (let i=0; i<4; i++) owners.set(side(face,i), []);
  }
  for (const [fi,face] of cage.faces.entries()) {
    for (let i=0; i<face.length; i++) {
      const list = owners.get(side(face,i));
      if (!list) continue;
      const first = list[0];
      if (first && (list.length > 1 || first.face === fi ||
          cage.faces[first.face]![first.slot] === face[i])) {
        return fail("A strip edge has inconsistent winding or more than two incident faces.");
      }
      list.push({face:fi,slot:i});
    }
  }

  const selected = new Set(faceIds);
  const endFaces = new Map<number, {slot:number; vertex:number}>();
  const touched = new Set<number>();
  const cuts = new Map<string, {vertex:number; from:number; t:number}>();
  const insertedVertices: number[] = [];
  const vertices = [...cage.vertices];
  for (const [i,hit] of crossings.entries()) {
    if (!hit || !Array.isArray(hit.edge) || hit.edge.length !== 2 ||
        !Number.isFinite(hit.t) || !(hit.t > 0 && hit.t < 1)) {
      return fail("Cuts must cross edge interiors; vertex hits are not supported.");
    }
    const {edge:[a,b],t} = hit;
    if (a===b || touched.has(a) || touched.has(b)) {
      return fail("Repeated edges, closed paths, shared corners and branches are not supported.");
    }
    const id = key(a,b), incident = owners.get(id);
    if (!incident || ![a,b].every(v => Number.isInteger(v) && vertices[v]?.length === 3 &&
        v < cage.vertices.length && vertices[v]!.every(Number.isFinite))) {
      return fail("A crossing is not on a valid authored strip edge.");
    }
    const expected = [faceIds[i-1],faceIds[i]].filter((v): v is number => v !== undefined);
    if (expected.some(fi => !incident.some(o => o.face === fi))) {
      return fail("The crossing does not connect the specified consecutive faces.");
    }
    const p = cage.vertices[a]!, q = cage.vertices[b]!;
    const point = addPt(scalePt(p,1-t),scalePt(q,t));
    if (!point.every(Number.isFinite) || [p,q].some(v => v.every((x,j) => x === point[j]))) {
      return fail("A crossing collapses onto an endpoint or is non-finite.");
    }
    const vertex = vertices.push(point)-1;
    for (const {face,slot} of incident) {
      if (expected.includes(face)) continue;
      const f = cage.faces[face]!;
      if (selected.has(face) || endFaces.has(face) || f.length < 3 || new Set(f).size !== f.length) {
        return fail("The strip revisits a face or has an ambiguous endpoint.");
      }
      endFaces.set(face,{slot,vertex});
    }
    cuts.set(id,{vertex,from:a,t});
    insertedVertices.push(vertex);
    touched.add(a); touched.add(b);
  }

  const out = cloneSubDCage(cage);
  out.vertices = out.vertices.concat(vertices.slice(cage.vertices.length));
  const insertedEdges: Pair[] = [], facePairs: Pair[] = [];
  for (const [i,fi] of faceIds.entries()) {
    const f = cage.faces[fi]!;
    const entry = key(...crossings[i]!.edge);
    const slot = f.findIndex((_,j) => side(f,j) === entry);
    if (slot < 0 || side(f,(slot+2)%4) !== key(...crossings[i+1]!.edge)) {
      return fail("A Knife segment must connect opposite edges of its quad.");
    }
    const a=f[slot]!, b=f[(slot+1)%4]!, c=f[(slot+2)%4]!, d=f[(slot+3)%4]!;
    const u=insertedVertices[i]!, v=insertedVertices[i+1]!;
    const normal = crossPt(subPt(vertices[c]!,vertices[a]!),subPt(vertices[d]!,vertices[b]!));
    const first = [a,u,v,d], second = [u,b,c,v];
    if (![f,first,second].every(face => positiveTurns(face,vertices,normal))) {
      return fail("A source or child quad is concave, inverted or degenerate.");
    }
    out.faces[fi] = first;
    facePairs.push([fi,out.faces.push(second)-1]);
    insertedEdges.push([u,v]);
  }

  // Insert only the shared point in the adjacent uncut polygon. Rotate so
  // the box renderer's triangle fan does not start on the collinear split.
  for (const [fi,{slot,vertex}] of endFaces) {
    const f = cage.faces[fi]!;
    const rotated = Array.from({length:f.length},(_,i) => f[(slot+2+i)%f.length]!);
    rotated.splice(rotated.length-1,0,vertex);
    out.faces[fi] = rotated;
  }
  if (cage.creases) {
    out.creases = cage.creases.flatMap<Pair>(([a,b]) => {
      const cut = cuts.get(key(a,b));
      return cut ? [[a,cut.vertex],[cut.vertex,b]] : [[a,b]];
    });
  }
  if (cage.softCreases) {
    out.softCreases = [];
    for (const [a,b,x,y] of cage.softCreases) {
      const cut = cuts.get(key(a,b));
      if (!cut) { out.softCreases.push([a,b,x,y]); continue; }
      const t = cut.from === a ? cut.t : 1-cut.t;
      const m = x*(1-t) + y*t;
      out.softCreases.push([a,cut.vertex,x,m],[cut.vertex,b,m,y]);
    }
  }
  return {ok:true,cage:out,insertedVertices,insertedEdges,facePairs};
}
