import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import { toPt } from "../../core/geometry/math";
import { makePencilSurface } from "../../core/geometry/pencilSurface";

export const MAX_OWNED_PENCIL_EDGES=255; // Leave one slot for the closing edge.
const same=(a:Vec3,b:Vec3)=>a.x===b.x && a.y===b.y && a.z===b.z;

/** Only this specific ordered draft is considered, never a scene graph search. */
export function planPencilClosure(
  prior: readonly CurveData[], closing:CurveData, live: readonly CurveData[],
): {face:TriMeshData | null; consumed:ReadonlySet<CurveData>} | undefined {
  if (prior.length<2 || prior.length>MAX_OWNED_PENCIL_EDGES ||
      !prior[0]?.points[0] || !closing.points[1] || !same(prior[0].points[0],closing.points[1])) return;
  const consumed=new Set<CurveData>();
  const ids=new Set<string>();
  const current=new Set(live);
  const all=[...prior,closing];
  for(let i=0;i<all.length;i++){
    const edge=all[i]!;
    if (!edge.id || edge.kind!=="Line" || edge.closed || edge.points.length!==2 ||
        edge.layer!==closing.layer || (i && !same(all[i-1]!.points[1]!,edge.points[0]!)) ||
        ids.has(edge.id) || (i<prior.length && !current.has(edge)))
      return {face:null,consumed:new Set()};
    ids.add(edge.id);
    if (i<prior.length) consumed.add(edge);
  }
  return {face:makePencilSurface([...all.map(e=>toPt(e.points[0]!)),toPt(closing.points[1]!)],closing.layer),consumed};
}
