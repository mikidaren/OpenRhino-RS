import type { SubDCage } from "../core/geometry/subd";
import type { KnifeCrossing, knifeSubDStrip } from "../core/geometry/subdKnifeStrip";
import type { SubObjectSelection } from "../types/blueprint";

/** The perspective divide makes a screen-space fraction non-affine in 3D.
 * In an orthographic pane both homogeneous weights are 1. */
export function controlEdgeFraction(screenT:number, w0:number, w1:number):number | undefined {
  if (![screenT,w0,w1].every(Number.isFinite) || w0<=0 || w1<=0 || screenT<=0 || screenT>=1) return;
  const t = screenT*w0 / ((1-screenT)*w1 + screenT*w0);
  return t>0 && t<1 ? t : undefined;
}

type Strip = { hits: KnifeCrossing[]; faces: number[]; cut?: Extract<ReturnType<typeof knifeSubDStrip>,{ok:true}> };
export const emptyStrip = ():Strip => ({ hits:[],faces:[] });

/** Each pair of consecutive clicks must identify exactly one common quad.
 * No raycast triangle IDs, guessed far-side intersections or auto-ring completion. */
export function extendStrip(id:string, source:SubDCage, prev:Strip,
  pick:SubObjectSelection|null, knife:typeof knifeSubDStrip):Strip {
  const c=pick?.controlComponent, t=pick?.controlEdgeParameter;
  if (pick?.meshId!==id || c?.kind!=="edge" || t===undefined || !(t>0 && t<1))
    throw Error("Click inside a visible box edge on the same SubD, away from corners.");
  const hit = {edge:c.vertices,t};
  function has(f:number[], h:KnifeCrossing) {
    const [a,b]=h.edge, i=f.indexOf(a);
    return i>=0 && (f[(i+1)%f.length]===b || f[(i+f.length-1)%f.length]===b);
  }
  const before = prev.hits[prev.hits.length-1];
  const ids:number[]=[];
  source.faces.forEach((f,i)=>{
    if (f.length===4 && has(f,hit) && (!before || has(f,before))) ids.push(i);
  });
  if (!ids.length || (before && ids.length!==1))
    throw Error("Choose the opposite edge of exactly one adjoining quad.");
  if (!before) return {faces:[],hits:[hit]};
  const hits=[...prev.hits,hit], faces=[...prev.faces,ids[0]!];
  const cut=knife(source,faces,hits);
  if (!cut.ok) throw Error(cut.error);
  return {hits,faces,cut};
}
