import type { SubObjectSelection } from "../../types/blueprint";
import type { SubDCage } from "./subd";

type Cage = Pick<SubDCage,"vertices"|"faces">;
type Cages = ReadonlyMap<string,Cage>;
type Input = Pick<SubObjectSelection,"meshId"|"controlComponent">;
type Half = { from:number; to:number; face:number; next?:Half; prev?:Half; twin?:Half };
const fail = (error:string) => ({ok:false as const,error});
const pick = (meshId:string,index:number) => ({meshId,controlComponent:{kind:"face" as const,index}});
const invalid = "Invalid or non-manifold SubD cage.";

/** One oriented vertex fan per vertex; no use of display mesh IDs or coordinates. */
function topology(cage:Cage) {
  const sides = new Map<string,Half>(), fans = new Map<number,Half[]>();
  const seen = new Set<string>();
  const faces:Half[][]=[];
  for (const f of cage.faces) {
    if (f.length<3 || new Set(f).size!==f.length ||
        f.some(v=>!Number.isInteger(v) || v<0 || v>=cage.vertices.length)) return fail(invalid);
    const signature=[...f].sort((a,b)=>a-b).join(":");
    if (seen.has(signature)) return fail(invalid);
    seen.add(signature);
    const edges:Half[]=[];
    for (let i=0; i<f.length; i++) {
      const from=f[i]!,to=f[(i+1)%f.length]!;
      const id=from+":"+to;
      if (sides.has(id)) return fail("Non-manifold edge or inconsistent SubD winding.");
      const h:Half={from,to,face:faces.length,twin:sides.get(to+":"+from)};
      if (h.twin) h.twin.twin=h;
      sides.set(id,h);
      edges.push(h);
      if (!fans.has(from)) fans.set(from,[]);
      fans.get(from)!.push(h);
    }
    edges.forEach((h,i)=>{h.next=edges[(i+1)%edges.length]; h.prev=edges[(i+edges.length-1)%edges.length];});
    faces.push(edges);
  }
  for (const fan of fans.values()) {
    const start=fan.find(h=>!h.twin) ?? fan[0]!;
    let h:Half|undefined=start, count=0;
    do {
      if (++count>fan.length) return fail(invalid);
      // Around the origin, walk backwards using the previous edge's twin.
      h=h.prev!.twin;
    } while (h && h!==start);
    if (count!==fan.length) return fail(invalid);
  }
  return {ok:true as const,faces};
}

function prepare(cages:Cages, base:readonly Input[], seed?:Input) {
  const groups = new Map<string,{faces:Half[][]; selected:Set<number>}>();
  const selection:ReturnType<typeof pick>[]=[];
  const all=seed ? [...base,seed] : base;
  for (let i=0;i<all.length;i++) {
    const {meshId,controlComponent:c}=all[i]!;
    const cage=cages.get(meshId);
    if (!cage || c?.kind!=="face" || !Number.isInteger(c.index) || c.index<0 || c.index>=cage.faces.length)
      return fail("Pick a current SubD control face.");
    if (!groups.has(meshId)) {
      const t=topology(cage);
      if (!t.ok) return t;
      groups.set(meshId,{faces:t.faces,selected:new Set()});
    }
    const {selected}=groups.get(meshId)!;
    if (i<base.length && !selected.has(c.index)) {
      selected.add(c.index);
      selection.push(pick(meshId,c.index));
    }
  }
  return {ok:true as const,groups,selection};
}

/** Add only the clicked region. Already selected faces and naked sides block
 * traversal. Diagonal contacts cannot leak; all previous parents are retained. */
export function selectSubDFacesToBoundary(cages:Cages,base:readonly Input[],seed:Input,options:{requireBarrier?:boolean}={}) {
  if (seed?.controlComponent?.kind!=="face") return fail("Pick a SubD face.");
  const data=prepare(cages,base,seed);
  if (!data.ok) return data;
  const {meshId,controlComponent:{index}}=seed;
  const {faces,selected}=data.groups.get(meshId)!;
  if (selected.has(index)) return {ok:true as const,selection:data.selection,added:[]};
  const region=new Set([index]);
  let bounded=false, barrier=false;
  for (const face of region) {
    for (const {twin} of faces[face]!) {
      if (!twin) bounded=true;
      else if (selected.has(twin.face)) barrier=true;
      else region.add(twin.face);
    }
  }
  if (!barrier && options.requireBarrier) return fail("Select boundary faces on this connected component first.");
  if (!bounded && !barrier) return fail("No selected faces or naked border on this closed component.");
  const added=[...region].sort((a,b)=>a-b).map(i=>pick(meshId,i));
  return {ok:true as const,selection:data.selection.concat(added),added};
}

/** Separate utility, NOT the result of SelFacesToBoundary. Cyclic vertex IDs
 * preserve authored winding including holes. Turn inside the selected fan at
 * each corner so two patches sharing just a vertex cannot switch outlines. */
export function subdFaceBoundaries(cages:Cages,base:readonly Input[]) {
  if (!base.length) return fail("Select SubD faces first.");
  const data=prepare(cages,base);
  if (!data.ok) return data;
  const boundaries:{meshId:string;loops:number[][]}[]=[];
  for (const meshId of [...data.groups.keys()].sort()) {
    const {faces,selected}=data.groups.get(meshId)!;
    const pending=new Set<Half>();
    for (const i of [...selected].sort((a,b)=>a-b)) for (const h of faces[i]!)
      if (!h.twin || !selected.has(h.twin.face)) pending.add(h);
    const loops:number[][]=[];
    for (const start of pending) {
      let h=start;
      const loop:number[]=[];
      do {
        if (!pending.delete(h)) return fail(invalid);
        loop.push(h.from);
        h=h.next!;
        while (h.twin && selected.has(h.twin.face)) h=h.twin.next!;
      } while (h!==start);
      let first=0;
      for (let i=1;i<loop.length;i++) if (loop[i]!<loop[first]!) first=i;
      loops.push(loop.slice(first).concat(loop.slice(0,first)));
    }
    loops.sort((a,b)=>a[0]!-b[0]! || a[1]!-b[1]!);
    boundaries.push({meshId,loops});
  }
  return {ok:true as const,boundaries};
}
