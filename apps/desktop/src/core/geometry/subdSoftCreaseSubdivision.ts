import { addPt, scalePt, type Pt } from "./math";
import { softCreaseEdgeKey as key, type SoftCrease } from "./subdSoftCrease";

export function biasPoint(base: Pt, sharp: Pt, strength: number): Pt {
  return strength>=1 ? sharp : addPt(scalePt(base,1-strength),scalePt(sharp,strength));
}

/** Sparse per-step state; ordinary cages skip this work entirely. */
export function softStep(weights: SoftCrease[]) {
  const edge = new Map<string,number>();
  const vertex = new Map<number,Map<number,number>>();
  function tag(a:number,b:number,s:number) {
    if (s<=0) return;
    const neighbours = vertex.get(a) ?? new Map<number,number>();
    neighbours.set(b,s);
    vertex.set(a,neighbours);
  }
  for (const [a,b,x,y] of weights) {
    edge.set(key(a,b),(x+y)/2);
    tag(a,b,x); tag(b,a,y);
  }
  return {edge,vertex};
}

export function refineSoftCreases(weights: SoftCrease[], indices: Map<string,number>): SoftCrease[] {
  const result: SoftCrease[] = [];
  for (const [a,b,x,y] of weights) {
    const v = indices.get(key(a,b));
    if (v===undefined) continue;
    const u = Math.max(0,x-1), w = Math.max(0,y-1), m = (u+w)/2;
    if (m>0) result.push([a,v,u,m],[v,b,m,w]);
  }
  return result;
}
