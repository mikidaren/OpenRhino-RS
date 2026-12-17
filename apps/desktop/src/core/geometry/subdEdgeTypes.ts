import { subdivisionEdgeKey as key, type SubDCage } from "./subdKey";
import { readSoftCreases } from "./subdSoftCrease";

export const subDEdgeTypes = ["Smooth","Weighted","Crease","Boundary"] as const;
export type SubDEdgeType = typeof subDEdgeTypes[number];
type Edge = { meshId:string; vertices:[number,number]; type:SubDEdgeType };
type Report = {
  ok:true; edges:Edge[]; counts:Record<SubDEdgeType,number>; available:SubDEdgeType[];
};
const fail = (error:string) => ({ok:false as const,error});

/** Each control vertex must have one connected fan (cycle or open path).
 * An oriented face contributes a directed link from predecessor to successor.
 * Opposite half-edge winding ensures at most one predecessor and successor. */
function singleFan(links:Map<number,number>) {
  const incoming = new Set(links.values());
  let start = links.keys().next().value!;
  for (const v of links.keys()) if (!incoming.has(v)) { start=v; break; }
  let v:number|undefined=start, visited=0;
  do {
    v=links.get(v);
    visited++;
  } while (v!==undefined && v!==start && links.has(v) && visited<=links.size);
  return visited===links.size;
}

/** Explicit selected, editable mesh IDs only. Never infer proximity from curves,
 * evaluate subdivision, or identify components by their rendered triangle IDs. */
export function classifySubDEdges(
  ids:readonly string[], cages:ReadonlyMap<string,SubDCage>,
): Report | ReturnType<typeof fail> {
  if (!ids.length) return fail("Select SubD objects first.");
  const edges:Edge[]=[];
  const counts={Smooth:0,Weighted:0,Crease:0,Boundary:0};
  for (const meshId of new Set(ids)) {
    const c=cages.get(meshId);
    if (!meshId || !c?.faces.length) return fail("Missing or empty selected SubD.");
    const owners=new Map<string,{a:number;b:number;paired:boolean}>();
    const fans=new Map<number,Map<number,number>>();
    const faces=new Set<string>();
    for (const f of c.faces) {
      if (f.length<3 || new Set(f).size!==f.length || f.some(v=>
          !Number.isInteger(v) || !c.vertices[v] || !c.vertices[v]!.every(Number.isFinite)))
        return fail("Invalid control face.");
      const signature=[...f].sort((a,b)=>a-b).join(",");
      if (faces.has(signature)) return fail("Duplicate control face.");
      faces.add(signature);
      for (let i=0;i<f.length;i++) {
        const a=f[i]!, b=f[(i+1)%f.length]!, prev=f[(i+f.length-1)%f.length]!;
        const id=key(a,b), owner=owners.get(id);
        if (!owner) owners.set(id,{a,b,paired:false});
        else if (owner.paired || owner.a!==b) return fail("Non-manifold or inconsistently wound control edge.");
        else owner.paired=true;
        let fan=fans.get(a);
        if (!fan) fans.set(a,fan=new Map());
        fan.set(prev,b);
      }
    }
    for (const fan of fans.values()) if (!singleFan(fan)) return fail("Disconnected control vertex fan.");
    const hard=new Set<string>();
    for (const [a,b] of c.creases??[]) {
      if (!Number.isInteger(a) || !Number.isInteger(b) || !owners.has(key(a,b)))
        return fail("Stale crease edge.");
      hard.add(key(a,b));
    }
    const weights=c.softCreases?.length ? readSoftCreases(c.softCreases,c.faces,c.creases??[]) : [];
    if (!weights) return fail("Invalid or conflicting soft crease.");
    const weighted=new Set(weights.map(([a,b])=>key(a,b)));
    const batch:Edge[]=[];
    for (const [id,{a,b,paired}] of owners) {
      const type=!paired?"Boundary":hard.has(id)?"Crease":weighted.has(id)?"Weighted":"Smooth";
      counts[type]++;
      batch.push({meshId,vertices:a<b?[a,b]:[b,a],type});
    }
    batch.sort(({vertices:a},{vertices:b})=>a[0]-b[0] || a[1]-b[1]);
    for (const edge of batch) edges.push(edge);
  }
  return {ok:true,edges,counts,available:subDEdgeTypes.filter(t=>counts[t]>0)};
}

export function selectSubDEdges(report:Report, enabled:readonly SubDEdgeType[]) {
  const wanted=new Set(enabled);
  return report.edges.filter(e=>wanted.has(e.type)).map(({meshId,vertices:[a,b]})=>({
    meshId,controlComponent:{kind:"edge" as const,vertices:[a,b] as [number,number]},
  }));
}
