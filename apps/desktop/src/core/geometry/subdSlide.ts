import { formatCoordinateTriple, parseModelLength, type MeasurementUnit } from "../measurement";
import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";
import { cloneSubDCage, subdivisionEdgeKey as key, type SubDCage } from "./subd";

type Edge = readonly [number,number];
type Rail = Map<number,number>;
type Result = {ok:true; cage:SubDCage; changed:number} | {ok:false; message:string};
const fail = (message:string):Result => ({ok:false,message:"Slide: "+message});

/** Linear Across only. Positive goes toward the lower-index face on the
 * first selected edge. Propagate a shared crossing rail, NOT a world delta. */
export function slideAcross(cage:SubDCage, edges:readonly Edge[], options:Record<string,string>, units:MeasurementUnit):Result {
  const opts = new Map(Object.entries(options).map(([k,v])=>[k.toLowerCase(),v.trim().toLowerCase()]));
  const mode = opts.get("offsetmode") ?? "proportional";
  if ([...opts.keys()].some(k=>!["distance","offsetmode","direction","smoothness"].includes(k)) ||
      !["absolute","proportional"].includes(mode) || (opts.get("direction") ?? "across") !== "across" ||
      Number(opts.get("smoothness") ?? 0)!==0) return fail("Only edge Across, Smoothness=0, OffsetMode=Proportional or Absolute is supported.");
  if (!edges.length) return fail("Select one interior control edge or a contiguous loop.");
  const incident = new Map<number,Edge[]>();
  const sides = new Map<string,Rail[]>();
  for (const edge of edges) {
    const k = key(...edge);
    if (sides.has(k)) return fail("Repeated edge.");
    sides.set(k,[]);
    for (const v of edge) {
      const list = incident.get(v) ?? [];
      list.push(edge);
      if (list.length>2) return fail("Branched chain.");
      incident.set(v,list);
    }
  }
  const affected:number[][] = [];
  const counts = new Map<string,number>();
  const neighbors = new Map<number,Set<number>>();
  for (const face of cage.faces) {
    if (!face.some(v=>incident.has(v))) continue;
    if (face.length!==4 || new Set(face).size!==4 ||
        face.some(v=>!Number.isInteger(v) || !cage.vertices[v]?.every(Number.isFinite))) return fail("Slide requires valid quad neighborhoods.");
    affected.push(face);
    for (let i=0;i<4;i++) {
      const a=face[i]!, b=face[(i+1)%4]!, prev=face[(i+3)%4]!, next=face[(i+2)%4]!;
      const k=key(a,b);
      if (incident.has(a) || incident.has(b)) {
        const count=(counts.get(k) ?? 0)+1;
        if (count>2) return fail("Non-manifold control edge.");
        counts.set(k,count);
      }
      if (incident.has(a)) {
        const ring=neighbors.get(a) ?? new Set<number>();
        ring.add(prev).add(b);
        neighbors.set(a,ring);
        if (ring.size>4) return fail("Cannot slide through a pole.");
      }
      const owners=sides.get(k);
      if (!owners) continue;
      if (incident.has(prev) || incident.has(next)) return fail("Selected edges must cross opposite rails, not turn through a face.");
      owners.push(new Map([[a,prev],[b,next]]));
    }
  }
  for (const [v,list] of incident) {
    const ring=neighbors.get(v);
    if (!ring || (list.length===2 && (ring.size!==4 || [...ring].some(w=>counts.get(key(v,w))!==2))))
      return fail("Broken chain or ambiguous crossing rails.");
  }
  const raw=opts.get("distance") ?? "";
  const amount=mode==="absolute" ? parseModelLength(raw,units) ?? NaN :
    /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/.test(raw) ? Number(raw) : NaN;
  const rails:Rail = new Map();
  const queue:Edge[]=[edges[0]!];
  const seen = new Set<string>();
  for (let i=0;i<queue.length;i++) {
    const edge=queue[i]!, k=key(...edge);
    if (seen.has(k)) continue;
    const owners=sides.get(k)!;
    if (owners.length!==2 || edge.some(v=>owners[0]!.get(v)===owners[1]!.get(v)))
      return fail("Choose an interior control edge between two distinct quads.");
    const candidates = i===0 ? [owners[amount<0 ? 1 : 0]!] :
      owners.filter(side=>edge.every(v=>!rails.has(v) || rails.get(v)===side.get(v)));
    if (candidates.length!==1) return fail("Cannot continue on the same side of the loop.");
    seen.add(k);
    for (const [v,to] of candidates[0]!) {
      rails.set(v,to);
      for (const other of incident.get(v)!) if (!seen.has(key(...other))) queue.push(other);
    }
  }
  if (seen.size!==edges.length || new Set(rails.values()).size!==rails.size) return fail("Select one continuous strip with separate crossing rails.");
  if (!Number.isFinite(amount) || amount===0) {
    const v=edges[0]![0], [pos,neg]=sides.get(key(...edges[0]!))!;
    return fail("Enter Slide 0.25 or Slide -0.25 (fraction), or Slide 1m OffsetMode=Absolute (bare lengths: "+units+"). At vertex "+v+
      ", + toward "+formatCoordinateTriple(cage.vertices[pos!.get(v)!]!,units)+"; - toward "+formatCoordinateTriple(cage.vertices[neg!.get(v)!]!,units)+".");
  }
  const out=cloneSubDCage(cage);
  for (const [v,to] of rails) {
    const p=cage.vertices[v]!, delta=subPt(cage.vertices[to]!,p), len=lengthPt(delta);
    const t=Math.abs(amount)/(mode==="absolute" ? len : 1);
    if (!Number.isFinite(len) || !(len>0 && t>0 && t<1)) return fail("Stop before the end of every crossing edge. No vertices moved.");
    out.vertices[v]=addPt(p,scalePt(delta,t));
  }
  // A partial slide can fold an adjacent quad even without reaching a rail endpoint.
  for (const face of affected) for (let i=0;i<4;i++) {
    const corner=(vertices:Pt[])=>{
      const p=vertices[face[i]!]!;
      return crossPt(subPt(vertices[face[(i+1)%4]!]!,p),subPt(vertices[face[(i+3)%4]!]!,p));
    };
    const old=corner(cage.vertices), next=corner(out.vertices);
    if (!(dotPt(old,next)>1e-10*dotPt(old,old))) return fail("Slide would collapse or turn a control face.");
  }
  return {ok:true,cage:out,changed:rails.size};
}
