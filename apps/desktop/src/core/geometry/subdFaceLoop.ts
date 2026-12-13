import type { SubDCage } from "./subd";
import { selectSubDEdgeChain } from "./subdEdgeSelection";

type Edge = readonly [number,number];
const key = ([a,b]:Edge) => a < b ? a+":"+b : b+":"+a;
const fail = (error:string) => ({ok:false as const,error});

/**
 * A shared control edge seeds both sides of a strip. Face i lies between
 * edges i and i+1 (wrapped when closed). No stepping through a vertex:
 * a pole is harmless while the opposite edge of each quad is unambiguous.
 */
export function selectSubDFaceLoop(cage:Pick<SubDCage,"vertices"|"faces">, seed:Edge) {
  const ring = selectSubDEdgeChain(cage,seed,"ring");
  if (!ring.ok) return ring;
  const {edges,seedIndex,closed,stops} = ring;
  if (!closed && (seedIndex===0 || seedIndex===edges.length-1)) {
    return fail("Pick an edge shared by two SubD quads.");
  }
  const ambiguous = "Ambiguous SubD face strip.";
  const slots = new Map(edges.map((edge,i)=>[key(edge),i]));
  const count = closed ? edges.length : edges.length-1;
  const faces = Array<number>(count).fill(-1);
  for (let i=0; i<cage.faces.length; i++) {
    const f=cage.faces[i]!;
    if (f.length!==4) continue;
    let found=false;
    for (let j=0; j<4; j++) {
      const slot=slots.get(key([f[j]!,f[(j+1)%4]!]));
      if (slot===undefined || slot>=count) continue;
      const opposite=slots.get(key([f[(j+2)%4]!,f[(j+3)%4]!]));
      if (opposite!==(slot+1)%edges.length) continue;
      if (found || faces[slot]!==-1) return fail(ambiguous);
      faces[slot]=i;
      found=true;
    }
  }
  // A folded pair sharing more than one side cannot define a unique strip.
  if (faces.some(id=>id<0)) return fail(ambiguous);
  for (let i=closed ? 0 : 1; i<count; i++) {
    const prev=cage.faces[faces[(i+count-1)%count]!]!;
    const curr=cage.faces[faces[i]!]!;
    if (prev.filter(v=>curr.includes(v)).length!==2) return fail(ambiguous);
  }
  return {ok:true as const,faces,edges,seedIndex,closed,stops};
}
